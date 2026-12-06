//! Generic raw aPLib, zlib, and legacy cipher primitives for offline recipes.
//! Zlib consumes exactly one complete stream. Raw aPLib requires its terminator,
//! consumes every input byte, and ignores unused bits in its final tag byte.
//! Blowfish is big-endian ECB without padding; RC4 accepts 1..=256-byte keys.
//! `inflate` retains exact output lengths; `inflate_bounded` accepts any actual
//! size up to its limit and rejects truncation, trailing bytes and extra streams.
use crate::{
    PatchError, PatchErrorKind,
    buffer::{self, BoundedWriter},
    error::check_cancelled,
    storage::scratch,
};
use blowfish::{
    Blowfish,
    cipher::{Block, BlockCipherDecrypt, BlockCipherEncrypt, KeyInit, StreamCipher},
};
use flate2::{Compress, Compression, Decompress, FlushCompress, FlushDecompress, Status};
use mlua::{Buffer, Lua, Table, Value};
use std::{
    io::Write,
    sync::{Arc, atomic::AtomicBool},
};

const CHUNK: usize = 1024 * 1024;
const WORK: usize = 32 * 1024;

pub(crate) fn install(lua: &Lua, ctx: &Table, cancelled: Arc<AtomicBool>) -> mlua::Result<()> {
    let codec = lua.create_table()?;
    let flag = cancelled.clone();
    codec.set(
        "inflate",
        lua.create_function(move |lua, (bytes, expected): (Buffer, Value)| {
            let expected = expected_size(expected)?;
            let result = buffer::input(lua, bytes, |bytes| inflate(bytes, expected, &flag))?;
            buffer::output(lua, &result)
        })?,
    )?;
    let flag = cancelled.clone();
    codec.set(
        "inflate_prefix",
        lua.create_function(move |lua, (bytes, expected): (Buffer, Value)| {
            let expected = expected_size(expected)?;
            let (result, consumed) =
                buffer::input(lua, bytes, |bytes| inflate_prefix(bytes, expected, &flag))?;
            Ok((buffer::output(lua, &result)?, consumed))
        })?,
    )?;
    let flag = cancelled.clone();
    codec.set(
        "inflate_bounded",
        lua.create_function(move |lua, (bytes, limit): (Buffer, Value)| {
            let limit = expected_size(limit)?;
            let result = buffer::input(lua, bytes, |bytes| inflate_bounded(bytes, limit, &flag))?;
            buffer::output(lua, &result)
        })?,
    )?;
    let flag = cancelled.clone();
    codec.set(
        "deflate",
        lua.create_function(move |lua, bytes: Buffer| {
            let result = buffer::input(lua, bytes, |bytes| deflate(bytes, &flag))?;
            buffer::output(lua, &result)
        })?,
    )?;
    let flag = cancelled.clone();
    codec.set(
        "aplib",
        lua.create_function(move |lua, (bytes, expected): (Buffer, Value)| {
            let expected = expected_size(expected)?;
            let result = buffer::input(lua, bytes, |bytes| aplib(bytes, expected, &flag))?;
            buffer::output(lua, &result)
        })?,
    )?;
    ctx.set("codec", codec)?;

    let crypto = lua.create_table()?;
    let flag = cancelled.clone();
    crypto.set(
        "blowfish",
        lua.create_function(move |lua, (bytes, key, decrypt): (Buffer, Buffer, bool)| {
            let result = buffer::input2(lua, bytes, key, |bytes, key| {
                blowfish(bytes, key, decrypt, &flag)
            })?;
            buffer::output(lua, &result)
        })?,
    )?;
    let flag = cancelled.clone();
    crypto.set(
        "newdes",
        lua.create_function(move |lua, (bytes, key, decrypt): (Buffer, Buffer, bool)| {
            let result = buffer::input2(lua, bytes, key, |bytes, key| {
                newdes(bytes, key, decrypt, &flag)
            })?;
            buffer::output(lua, &result)
        })?,
    )?;
    crypto.set(
        "rc4",
        lua.create_function(move |lua, (bytes, key, skip): (Buffer, Buffer, Value)| {
            let skip = buffer::integer(skip)?;
            let result = buffer::input2(lua, bytes, key, |bytes, key| {
                rc4(bytes, key, skip, &cancelled)
            })?;
            buffer::output(lua, &result)
        })?,
    )?;
    ctx.set("crypto", crypto)
}

fn expected_size(value: Value) -> mlua::Result<usize> {
    let value = buffer::integer(value)?;
    let size = usize::try_from(value).map_err(|cause| {
        mlua::Error::external(PatchError::with_source(
            PatchErrorKind::Bounds,
            "native length is not representable",
            cause,
        ))
    })?;
    buffer::bounded(size).map_err(mlua::Error::external)?;
    Ok(size)
}

fn codec_error(message: &'static str) -> PatchError {
    PatchError::new(PatchErrorKind::Codec, message)
}

// Robert Scott's NewDES permutation, used by legacy resource containers.
const NEWDES_S_BOX: [u8; 256] = [
    32, 137, 239, 188, 102, 125, 221, 72, 212, 68, 81, 37, 86, 237, 147, 149, 70, 229, 17, 124,
    115, 207, 33, 20, 122, 143, 25, 215, 51, 183, 138, 142, 146, 211, 110, 173, 1, 228, 189, 14,
    103, 78, 162, 36, 253, 167, 116, 255, 158, 45, 185, 50, 98, 168, 250, 235, 54, 141, 195, 247,
    240, 63, 148, 2, 224, 169, 214, 180, 62, 22, 117, 108, 19, 172, 161, 159, 160, 47, 43, 171,
    194, 175, 178, 56, 196, 112, 23, 220, 89, 21, 164, 130, 157, 8, 85, 251, 216, 44, 94, 179, 226,
    38, 90, 119, 40, 202, 34, 206, 35, 69, 231, 246, 29, 109, 74, 71, 176, 6, 60, 145, 65, 13, 77,
    151, 12, 127, 95, 199, 57, 101, 5, 232, 150, 210, 129, 24, 181, 10, 121, 187, 48, 193, 139,
    252, 219, 64, 88, 233, 96, 128, 80, 53, 191, 144, 218, 11, 106, 132, 155, 104, 91, 136, 31, 42,
    243, 66, 126, 135, 30, 26, 87, 186, 182, 154, 242, 123, 82, 166, 208, 39, 152, 190, 113, 205,
    114, 105, 225, 84, 73, 163, 99, 111, 204, 61, 200, 217, 170, 15, 198, 28, 192, 254, 134, 234,
    222, 7, 236, 248, 201, 41, 177, 156, 92, 131, 67, 249, 245, 184, 203, 9, 241, 0, 27, 46, 133,
    174, 75, 18, 93, 209, 100, 120, 76, 213, 16, 83, 4, 107, 140, 52, 58, 55, 3, 244, 97, 197, 238,
    227, 118, 49, 79, 230, 223, 165, 153, 59,
];

fn newdes(
    bytes: &[u8],
    key: &[u8],
    decrypt: bool,
    cancelled: &AtomicBool,
) -> Result<Vec<u8>, PatchError> {
    if key.len() != 15 {
        return Err(codec_error("NewDES requires a 15-byte key"));
    }
    let mut schedule = [0; 60];
    for (round, destination) in schedule.chunks_mut(7).enumerate() {
        let first = if decrypt { 11 + 8 * round } else { 7 * round };
        let second = if decrypt { first + 12 } else { first + 4 };
        for (index, byte) in destination.iter_mut().enumerate() {
            let source = if index < 4 {
                first + index
            } else {
                second + index - 4
            };
            *byte = key[source % key.len()];
        }
    }
    let mut output = bytes.to_vec();
    for (index, block) in output.chunks_exact_mut(8).enumerate() {
        if index % (WORK / 8) == 0 {
            check_cancelled(cancelled)?;
        }
        for round in schedule.chunks(7) {
            for column in 0..4 {
                block[4 + column] ^= NEWDES_S_BOX[usize::from(block[column] ^ round[column])];
            }
            if round.len() == 7 {
                block[1] ^= NEWDES_S_BOX[usize::from(block[4] ^ round[4])];
                block[2] ^= NEWDES_S_BOX[usize::from(block[4] ^ block[5])];
                block[3] ^= NEWDES_S_BOX[usize::from(block[6] ^ round[5])];
                block[0] ^= NEWDES_S_BOX[usize::from(block[7] ^ round[6])];
            }
        }
    }
    // The container leaves a final partial block as stored.
    Ok(output)
}

#[cfg(test)]
#[test]
fn newdes_preserves_a_legacy_container_partial_block() {
    let key = std::array::from_fn::<u8, 15, _>(|index| index as u8);
    let message = [0, 1, 2, 3, 4, 5, 6, 7, 0x2a];
    let encrypted = [0x25, 0x5c, 0xc7, 0x95, 0x3f, 0xee, 0x5a, 0xeb, 0x2a];
    let cancelled = AtomicBool::new(false);
    assert_eq!(
        newdes(&message, &key, false, &cancelled).unwrap(),
        encrypted
    );
    assert_eq!(newdes(&encrypted, &key, true, &cancelled).unwrap(), message);
}

fn inflate(bytes: &[u8], expected: usize, cancelled: &AtomicBool) -> Result<Vec<u8>, PatchError> {
    let (output, consumed) = inflate_prefix(bytes, expected, cancelled)?;
    if consumed != bytes.len() {
        return Err(codec_error("zlib trailing input mismatch"));
    }
    Ok(output)
}

fn inflate_prefix(
    bytes: &[u8],
    expected: usize,
    cancelled: &AtomicBool,
) -> Result<(Vec<u8>, usize), PatchError> {
    check_cancelled(cancelled)?;
    buffer::bounded(bytes.len())?;
    buffer::bounded(expected)?;
    let mut output = scratch(expected)?;
    let mut stream = Decompress::new(true);
    let mut probe = [0_u8; 1];
    loop {
        check_cancelled(cancelled)?;
        let before_in = stream.total_in() as usize;
        let before_out = stream.total_out() as usize;
        let end_in = bytes.len().min(before_in + CHUNK);
        // A one-byte probe lets the decoder consume the checksum at the exact
        // output boundary, while still detecting even one excess output byte.
        let target = if before_out == expected {
            &mut probe[..]
        } else {
            let end_out = expected.min(before_out + CHUNK);
            &mut output[before_out..end_out]
        };
        let status = stream
            .decompress(&bytes[before_in..end_in], target, FlushDecompress::None)
            .map_err(|cause| {
                PatchError::with_source(PatchErrorKind::Codec, "invalid zlib stream", cause)
            })?;
        let consumed = stream.total_in() as usize;
        let produced = stream.total_out() as usize;
        if produced > expected {
            return Err(codec_error("zlib output exceeds declared length"));
        }
        if status == Status::StreamEnd {
            if produced != expected {
                return Err(codec_error("zlib output length mismatch"));
            }
            check_cancelled(cancelled)?;
            return Ok((output, consumed));
        }
        if consumed == before_in && produced == before_out {
            return Err(codec_error("incomplete zlib stream"));
        }
    }
}

fn inflate_bounded(
    bytes: &[u8],
    limit: usize,
    cancelled: &AtomicBool,
) -> Result<Vec<u8>, PatchError> {
    check_cancelled(cancelled)?;
    buffer::bounded(bytes.len())?;
    buffer::bounded(limit)?;
    let mut stream = Decompress::new(true);
    let mut output = BoundedWriter::new();
    let mut work = [0_u8; WORK];
    loop {
        check_cancelled(cancelled)?;
        let before_in = stream.total_in() as usize;
        let before_out = stream.total_out() as usize;
        let end_in = bytes.len().min(before_in + CHUNK);
        // One extra byte detects overflow without allocating the declared limit.
        let capacity = WORK.min(limit.saturating_sub(before_out).saturating_add(1));
        let status = stream
            .decompress(
                &bytes[before_in..end_in],
                &mut work[..capacity],
                FlushDecompress::None,
            )
            .map_err(|_| codec_error("invalid zlib stream"))?;
        let produced = stream.total_out() as usize;
        if produced > limit {
            return Err(PatchError::new(
                PatchErrorKind::Bounds,
                "zlib output exceeds maximum length",
            ));
        }
        output
            .write_all(&work[..produced - before_out])
            .map_err(|cause| {
                let kind = if cause.kind() == std::io::ErrorKind::OutOfMemory {
                    PatchErrorKind::Memory
                } else {
                    PatchErrorKind::Bounds
                };
                PatchError::new(kind, "bounded zlib output failed")
            })?;
        if status == Status::StreamEnd {
            if stream.total_in() as usize != bytes.len() {
                return Err(codec_error("zlib trailing input mismatch"));
            }
            check_cancelled(cancelled)?;
            return Ok(output.finish());
        }
        if stream.total_in() as usize == before_in && produced == before_out {
            return Err(codec_error("incomplete zlib stream"));
        }
    }
}

fn deflate(bytes: &[u8], cancelled: &AtomicBool) -> Result<Vec<u8>, PatchError> {
    check_cancelled(cancelled)?;
    buffer::bounded(bytes.len())?;
    let mut stream = Compress::new(Compression::default(), true);
    let mut output = BoundedWriter::new();
    let mut work = [0_u8; WORK];
    loop {
        check_cancelled(cancelled)?;
        let before_in = stream.total_in() as usize;
        let before_out = stream.total_out();
        let end_in = bytes.len().min(before_in + CHUNK);
        let flush = if end_in == bytes.len() {
            FlushCompress::Finish
        } else {
            FlushCompress::None
        };
        let status = stream
            .compress(&bytes[before_in..end_in], &mut work, flush)
            .map_err(|cause| {
                PatchError::with_source(PatchErrorKind::Codec, "zlib compression failed", cause)
            })?;
        let produced = (stream.total_out() - before_out) as usize;
        output.write_all(&work[..produced]).map_err(|cause| {
            let kind = if cause.kind() == std::io::ErrorKind::OutOfMemory {
                PatchErrorKind::Memory
            } else if cause.kind() == std::io::ErrorKind::FileTooLarge {
                PatchErrorKind::Bounds
            } else {
                PatchErrorKind::Codec
            };
            PatchError::with_source(kind, "bounded zlib output failed", cause)
        })?;
        if status == Status::StreamEnd {
            if stream.total_in() as usize != bytes.len() {
                return Err(codec_error("zlib compression ended before input"));
            }
            check_cancelled(cancelled)?;
            return Ok(output.finish());
        }
        if stream.total_in() as usize == before_in && produced == 0 {
            return Err(codec_error("zlib compression made no progress"));
        }
    }
}

// The aPLib token format below is adapted from apultra's expand.c, with a new
// checked Rust reader, exact output allocation, and cancellation-aware copies.
// https://github.com/emmanuel-marty/apultra/blob/master/src/expand.c
//
// Copyright (C) 2019 Emmanuel Marty
//
// This software is provided 'as-is', without any express or implied
// warranty. In no event will the authors be held liable for any damages
// arising from the use of this software.
//
// Permission is granted to anyone to use this software for any purpose,
// including commercial applications, and to alter it and redistribute it
// freely, subject to the following restrictions:
//
// 1. The origin of this software must not be misrepresented; you must not
//    claim that you wrote the original software. If you use this software
//    in a product, an acknowledgment in the product documentation would be
//    appreciated but is not required.
// 2. Altered source versions must be plainly marked as such, and must not be
//    misrepresented as being the original software.
// 3. This notice may not be removed or altered from any source distribution.
struct AplibReader<'a> {
    bytes: &'a [u8],
    position: usize,
    tag: u8,
    mask: u8,
}

impl AplibReader<'_> {
    fn byte(&mut self) -> Result<u8, PatchError> {
        let byte = self
            .bytes
            .get(self.position)
            .copied()
            .ok_or_else(|| codec_error("incomplete aPLib stream"))?;
        self.position += 1;
        Ok(byte)
    }

    fn bit(&mut self) -> Result<usize, PatchError> {
        if self.mask == 0 {
            self.tag = self.byte()?;
            self.mask = 0x80;
        }
        let bit = usize::from(self.tag & self.mask != 0);
        self.mask >>= 1;
        Ok(bit)
    }

    fn gamma(&mut self) -> Result<usize, PatchError> {
        let mut value = 1_usize;
        loop {
            let bit = self.bit()?;
            value = value
                .checked_mul(2)
                .and_then(|value| value.checked_add(bit))
                .ok_or_else(|| codec_error("invalid aPLib gamma integer"))?;
            if self.bit()? == 0 {
                return Ok(value);
            }
        }
    }
}

fn aplib(bytes: &[u8], expected: usize, cancelled: &AtomicBool) -> Result<Vec<u8>, PatchError> {
    check_cancelled(cancelled)?;
    buffer::bounded(bytes.len())?;
    buffer::bounded(expected)?;
    if expected == 0 {
        return Err(codec_error("raw aPLib requires its first literal"));
    }
    let mut reader = AplibReader {
        bytes,
        position: 0,
        tag: 0,
        mask: 0,
    };
    let first = reader.byte()?;
    let mut output = scratch(expected)?;
    output[0] = first;
    let mut produced = 1;
    let mut last_offset = None;
    let mut follows_match = false;
    let mut commands = 0_u16;
    loop {
        // Even streams made entirely of literals or single-byte matches remain
        // cancellable; long matches additionally check each native copy chunk.
        if commands == 0 {
            check_cancelled(cancelled)?;
        }
        commands = (commands + 1) & 4095;
        if reader.bit()? == 0 {
            let literal = reader.byte()?;
            put_literal(&mut output, &mut produced, literal)?;
            follows_match = false;
        } else if reader.bit()? == 0 {
            let high = reader.gamma()?;
            let (offset, length) = if !follows_match && high == 2 {
                let offset = last_offset
                    .ok_or_else(|| codec_error("aPLib repeat has no previous offset"))?;
                (offset, reader.gamma()?)
            } else {
                let bias = if follows_match { 2 } else { 3 };
                let low = usize::from(reader.byte()?);
                let offset = high
                    .checked_sub(bias)
                    .and_then(|high| high.checked_mul(256))
                    .and_then(|high| high.checked_add(low))
                    .ok_or_else(|| codec_error("aPLib offset integer overflow"))?;
                let extra = if !(128..32000).contains(&offset) {
                    2
                } else if offset >= 1280 {
                    1
                } else {
                    0
                };
                let length = reader
                    .gamma()?
                    .checked_add(extra)
                    .ok_or_else(|| codec_error("aPLib length integer overflow"))?;
                last_offset = Some(offset);
                (offset, length)
            };
            copy_match(&mut output, &mut produced, offset, length, cancelled)?;
            follows_match = true;
        } else if reader.bit()? == 0 {
            let command = reader.byte()?;
            let offset = usize::from(command >> 1);
            if offset == 0 {
                // The original aPLib depacker ignores the short-form length bit
                // for offset zero, so both 0x00 and 0x01 terminate the stream.
                if produced != expected || reader.position != bytes.len() {
                    return Err(codec_error("aPLib length or trailing input mismatch"));
                }
                check_cancelled(cancelled)?;
                return Ok(output);
            }
            copy_match(
                &mut output,
                &mut produced,
                offset,
                2 + usize::from(command & 1),
                cancelled,
            )?;
            last_offset = Some(offset);
            follows_match = true;
        } else {
            let mut offset = 0;
            for _ in 0..4 {
                offset = offset * 2 + reader.bit()?;
            }
            if offset == 0 {
                put_literal(&mut output, &mut produced, 0)?;
            } else {
                copy_match(&mut output, &mut produced, offset, 1, cancelled)?;
            }
            follows_match = false;
        }
    }
}

fn put_literal(output: &mut [u8], produced: &mut usize, byte: u8) -> Result<(), PatchError> {
    let target = output
        .get_mut(*produced)
        .ok_or_else(|| codec_error("aPLib output exceeds declared length"))?;
    *target = byte;
    *produced += 1;
    Ok(())
}

fn copy_match(
    output: &mut [u8],
    produced: &mut usize,
    offset: usize,
    length: usize,
    cancelled: &AtomicBool,
) -> Result<(), PatchError> {
    if offset == 0 || offset > *produced {
        return Err(codec_error("invalid aPLib back-reference offset"));
    }
    let end = produced
        .checked_add(length)
        .filter(|end| *end <= output.len())
        .ok_or_else(|| codec_error("aPLib match exceeds declared length"))?;
    let start = *produced - offset;
    while *produced < end {
        check_cancelled(cancelled)?;
        // Double the initialized repeated prefix, preserving its phase when a
        // chunk boundary is not an exact multiple of the match offset.
        let source = start + (*produced - start) % offset;
        let count = (end - *produced).min(*produced - source).min(CHUNK);
        output.copy_within(source..source + count, *produced);
        *produced += count;
    }
    Ok(())
}

fn blowfish(
    bytes: &[u8],
    key: &[u8],
    decrypt: bool,
    cancelled: &AtomicBool,
) -> Result<Vec<u8>, PatchError> {
    check_cancelled(cancelled)?;
    buffer::bounded(bytes.len())?;
    if !bytes.len().is_multiple_of(8) {
        return Err(codec_error("Blowfish input must be 8-byte aligned"));
    }
    let cipher: Blowfish = Blowfish::new_from_slice(key).map_err(|cause| {
        PatchError::with_source(
            PatchErrorKind::Codec,
            "Blowfish key must contain 4 to 56 bytes",
            cause,
        )
    })?;
    let mut output = scratch(bytes.len())?;
    for (input, output) in bytes.chunks(CHUNK).zip(output.chunks_mut(CHUNK)) {
        check_cancelled(cancelled)?;
        for (input, output) in input
            .as_chunks::<8>()
            .0
            .iter()
            .zip(output.as_chunks_mut::<8>().0.iter_mut())
        {
            let input: &Block<Blowfish> = input.as_slice().try_into().expect("aligned block");
            let output: &mut Block<Blowfish> =
                output.as_mut_slice().try_into().expect("aligned block");
            if decrypt {
                cipher.decrypt_block_b2b(input, output);
            } else {
                cipher.encrypt_block_b2b(input, output);
            }
        }
    }
    check_cancelled(cancelled)?;
    Ok(output)
}

fn rc4(
    bytes: &[u8],
    key: &[u8],
    mut skip: u64,
    cancelled: &AtomicBool,
) -> Result<Vec<u8>, PatchError> {
    check_cancelled(cancelled)?;
    buffer::bounded(bytes.len())?;
    // rc4 0.2 overrides new_from_slice: its U32 default does not restrict this
    // constructor, which implements the full runtime 1..=256-byte key range.
    let mut cipher = rc4::Rc4::new_from_slice(key).map_err(|cause| {
        PatchError::with_source(
            PatchErrorKind::Codec,
            "RC4 key must contain 1 to 256 bytes",
            cause,
        )
    })?;
    let mut discard = [0_u8; WORK];
    while skip != 0 {
        check_cancelled(cancelled)?;
        let count = skip.min(WORK as u64) as usize;
        cipher
            .try_write_keystream(&mut discard[..count])
            .map_err(|cause| {
                PatchError::with_source(PatchErrorKind::Codec, "RC4 skip failed", cause)
            })?;
        skip -= count as u64;
    }
    check_cancelled(cancelled)?;
    let mut output = scratch(bytes.len())?;
    for (input, output) in bytes.chunks(CHUNK).zip(output.chunks_mut(CHUNK)) {
        check_cancelled(cancelled)?;
        cipher
            .try_apply_keystream_b2b(input, output)
            .map_err(|cause| {
                PatchError::with_source(PatchErrorKind::Codec, "RC4 transform failed", cause)
            })?;
    }
    check_cancelled(cancelled)?;
    Ok(output)
}
