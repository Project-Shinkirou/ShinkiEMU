//! Read the core's binary header without loading code or extracting the ZIP.
use std::{
    io::{Read, Seek, SeekFrom},
    path::Path,
};

use object::{
    Architecture, FileKind, LittleEndian, elf, macho, pe,
    read::{
        elf::FileHeader,
        macho::{FatArch, MachHeader, MachOFatFile32, MachOFatFile64},
        pe::ImageNtHeaders,
    },
};
use shinki_emu_manager_core::is_family_library_path;

pub(super) fn is_packaged_library(name: &str) -> bool {
    let path = Path::new(name);
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or("");
    (extension.eq_ignore_ascii_case("dll")
        || extension.eq_ignore_ascii_case("so")
        || extension.eq_ignore_ascii_case("dylib"))
        && is_family_library_path(&path.with_extension(std::env::consts::DLL_EXTENSION))
}

/// Standalone v2 requires the actual process target and a recognized dynamic-library
/// header. Linux and Android both use ELF, so the descriptor's full triple matters.
pub(super) fn check_v2(
    name: &str,
    triple: &str,
    mut reader: impl Read + Seek,
) -> Result<(), String> {
    const INVALID: &str = "SHINKI_EMU_CORE_PACKAGE_TARGET";
    let incompatible = || format!("{INVALID}: {triple}");
    if triple != env!("SHINKI_EMU_BUILD_TARGET") {
        return Err(incompatible());
    }
    let arch = match std::env::consts::ARCH {
        "x86_64" => Architecture::X86_64,
        "aarch64" => Architecture::Aarch64,
        _ => return Err(incompatible()),
    };
    if !is_family_library_path(Path::new(name)) {
        return Err(incompatible());
    }
    let size = reader.seek(SeekFrom::End(0)).map_err(|_| incompatible())?;
    let header = read_header(&mut reader, 0, size).map_err(|_| incompatible())?;
    let valid = match std::env::consts::DLL_EXTENSION {
        "dll" => check_pe64(&header, arch),
        "so" => check_elf64(&header, arch),
        "dylib" => match FileKind::parse(header.as_slice()) {
            Ok(FileKind::MachOFat32) => MachOFatFile32::parse(header.as_slice())
                .is_ok_and(|fat| check_fat(fat.arches(), size, arch, &mut reader)),
            Ok(FileKind::MachOFat64) => MachOFatFile64::parse(header.as_slice())
                .is_ok_and(|fat| check_fat(fat.arches(), size, arch, &mut reader)),
            _ => check_mach64(&header, arch),
        },
        _ => false,
    };
    if valid { Ok(()) } else { Err(incompatible()) }
}

fn read_header(
    reader: &mut (impl Read + Seek),
    offset: u64,
    size: u64,
) -> std::io::Result<Vec<u8>> {
    reader.seek(SeekFrom::Start(offset))?;
    let mut header = vec![0; size.min(64 * 1024) as usize];
    reader.read_exact(&mut header)?;
    Ok(header)
}

fn check_pe64(bytes: &[u8], arch: Architecture) -> bool {
    let Ok(dos) = pe::ImageDosHeader::parse(bytes) else {
        return false;
    };
    let Ok((header, _)) = pe::ImageNtHeaders64::parse(bytes, &mut dos.nt_headers_offset().into())
    else {
        return false;
    };
    let file = header.file_header();
    let machine = match arch {
        Architecture::X86_64 => pe::IMAGE_FILE_MACHINE_AMD64,
        Architecture::Aarch64 => pe::IMAGE_FILE_MACHINE_ARM64,
        _ => return false,
    };
    file.machine.get(LittleEndian) == machine
        && file
            .characteristics
            .get(LittleEndian)
            .contains(pe::IMAGE_FILE_DLL)
}

fn check_elf64(bytes: &[u8], arch: Architecture) -> bool {
    let Ok(header) = elf::FileHeader64::<LittleEndian>::parse(bytes) else {
        return false;
    };
    let machine = match arch {
        Architecture::X86_64 => elf::EM_X86_64,
        Architecture::Aarch64 => elf::EM_AARCH64,
        _ => return false,
    };
    header.is_little_endian()
        && header.e_machine(LittleEndian) == machine
        && header.e_type(LittleEndian) == elf::ET_DYN
        && header.e_version(LittleEndian) == 1 // EV_CURRENT (32-bit ELF header field)
        && header.e_ehsize(LittleEndian) == 64
}

fn check_mach64(bytes: &[u8], arch: Architecture) -> bool {
    let Ok(header) = macho::MachHeader64::<LittleEndian>::parse(bytes, 0) else {
        return false;
    };
    let cpu = match arch {
        Architecture::X86_64 => macho::CPU_TYPE_X86_64,
        Architecture::Aarch64 => macho::CPU_TYPE_ARM64,
        _ => return false,
    };
    header.is_little_endian()
        && header.cputype(LittleEndian) == cpu
        && header.filetype(LittleEndian) == macho::MH_DYLIB
}

fn check_fat<F: FatArch>(
    arches: &[F],
    size: u64,
    arch: Architecture,
    reader: &mut (impl Read + Seek),
) -> bool {
    let mut matching = arches.iter().filter(|slice| slice.architecture() == arch);
    let Some(slice) = matching.next() else {
        return false;
    };
    if matching.next().is_some() {
        return false;
    }
    let (offset, length) = slice.file_range();
    offset.checked_add(length).is_some_and(|end| end <= size)
        && read_header(reader, offset, length).is_ok_and(|header| check_mach64(&header, arch))
}
