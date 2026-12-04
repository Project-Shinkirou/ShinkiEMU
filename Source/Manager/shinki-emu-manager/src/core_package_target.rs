//! Read the core's binary header without loading code or extracting the ZIP.
use std::{collections::BTreeSet, io::Read, path::Path};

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
