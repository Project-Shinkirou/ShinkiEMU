//! Read the core's binary header without loading code or extracting the ZIP.
use std::{
    collections::BTreeSet,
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
    binary_format(
        path.extension()
            .and_then(|extension| extension.to_str())
            .unwrap_or(""),
    )
    .is_some()
        && is_family_library_path(&path.with_extension(std::env::consts::DLL_EXTENSION))
}

pub(super) fn check(name: &str, reader: impl Read) -> Result<(), String> {
    let extension = Path::new(name)
        .extension()
        .and_then(|extension| extension.to_str());
    let declared = extension
        .and_then(binary_format)
        .ok_or("SHINKI_EMU_CORE_PACKAGE_MANIFEST")?;
    let host = binary_format(std::env::consts::DLL_EXTENSION)
        .ok_or("SHINKI_EMU_CORE_UNSUPPORTED_TARGET")?;
    let mut header = Vec::new();
    reader
        .take(64 * 1024)
        .read_to_end(&mut header)
        .map_err(|_| "SHINKI_EMU_CORE_PACKAGE_FORMAT")?;

    let (format, architectures) = identify(&header).unwrap_or((declared, Vec::new()));
    let architectures: BTreeSet<_> = architectures
        .into_iter()
        .filter_map(architecture_name)
        .collect();
    if declared == host
        && format == host
        && (architectures.is_empty() || architectures.contains(&std::env::consts::ARCH))
    {
        return Ok(());
    }
    let incompatible = if format == host && declared != host {
        declared
    } else {
        format
    };
    let architectures = if incompatible == format {
        architectures.into_iter().collect::<Vec<_>>().join(",")
    } else {
        String::new()
    };
    Err(
        format!("SHINKI_EMU_CORE_PACKAGE_TARGET: {incompatible} {architectures}")
            .trim_end()
            .to_owned(),
    )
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

fn binary_format(extension: &str) -> Option<&'static str> {
    if extension.eq_ignore_ascii_case("dll") {
        Some("windows")
    } else if extension.eq_ignore_ascii_case("so") {
        Some("elf")
    } else if extension.eq_ignore_ascii_case("dylib") {
        Some("macho")
    } else {
        None
    }
}

fn identify(header: &[u8]) -> Option<(&'static str, Vec<Architecture>)> {
    Some(match FileKind::parse(header).ok()? {
        FileKind::Pe32 => (
            "windows",
            pe_architecture::<pe::ImageNtHeaders32>(header)
                .into_iter()
                .collect(),
        ),
        FileKind::Pe64 => (
            "windows",
            pe_architecture::<pe::ImageNtHeaders64>(header)
                .into_iter()
                .collect(),
        ),
        FileKind::Elf32 => (
            "elf",
            elf_architecture::<elf::FileHeader32<object::Endianness>>(header)
                .into_iter()
                .collect(),
        ),
        FileKind::Elf64 => (
            "elf",
            elf_architecture::<elf::FileHeader64<object::Endianness>>(header)
                .into_iter()
                .collect(),
        ),
        FileKind::MachO32 => (
            "macho",
            mach_architecture::<macho::MachHeader32<object::Endianness>>(header)
                .into_iter()
                .collect(),
        ),
        FileKind::MachO64 => (
            "macho",
            mach_architecture::<macho::MachHeader64<object::Endianness>>(header)
                .into_iter()
                .collect(),
        ),
        FileKind::MachOFat32 => (
            "macho",
            MachOFatFile32::parse(header)
                .ok()?
                .arches()
                .iter()
                .map(FatArch::architecture)
                .collect(),
        ),
        FileKind::MachOFat64 => (
            "macho",
            MachOFatFile64::parse(header)
                .ok()?
                .arches()
                .iter()
                .map(FatArch::architecture)
                .collect(),
        ),
        _ => return None,
    })
}

fn pe_architecture<P: ImageNtHeaders>(bytes: &[u8]) -> Option<Architecture> {
    let mut offset = pe::ImageDosHeader::parse(bytes)
        .ok()?
        .nt_headers_offset()
        .into();
    let (header, _) = P::parse(bytes, &mut offset).ok()?;
    Some(match header.file_header().machine.get(LittleEndian) {
        pe::IMAGE_FILE_MACHINE_AMD64 | pe::IMAGE_FILE_MACHINE_ARM64EC => Architecture::X86_64,
        pe::IMAGE_FILE_MACHINE_ARM64 => Architecture::Aarch64,
        pe::IMAGE_FILE_MACHINE_I386 => Architecture::I386,
        pe::IMAGE_FILE_MACHINE_ARMNT => Architecture::Arm,
        _ => return None,
    })
}

fn elf_architecture<E: FileHeader>(bytes: &[u8]) -> Option<Architecture> {
    let header = E::parse(bytes).ok()?;
    Some(match header.e_machine(header.endian().ok()?) {
        elf::EM_X86_64 => Architecture::X86_64,
        elf::EM_AARCH64 => Architecture::Aarch64,
        elf::EM_386 => Architecture::I386,
        elf::EM_ARM => Architecture::Arm,
        _ => return None,
    })
}

fn mach_architecture<M: MachHeader>(bytes: &[u8]) -> Option<Architecture> {
    let header = M::parse(bytes, 0).ok()?;
    Some(match header.cputype(header.endian().ok()?) {
        macho::CPU_TYPE_X86_64 => Architecture::X86_64,
        macho::CPU_TYPE_ARM64 => Architecture::Aarch64,
        macho::CPU_TYPE_X86 => Architecture::I386,
        macho::CPU_TYPE_ARM => Architecture::Arm,
        _ => return None,
    })
}

fn architecture_name(architecture: Architecture) -> Option<&'static str> {
    Some(match architecture {
        Architecture::X86_64 => "x86_64",
        Architecture::Aarch64 => "aarch64",
        Architecture::I386 => "x86",
        Architecture::Arm => "arm",
        _ => return None,
    })
}
