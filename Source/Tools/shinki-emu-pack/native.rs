use crate::{Platform, archive};
use anyhow::{Result, bail, ensure};
use object::{Architecture, Object, ObjectKind, macho, read::macho::MachHeader};
use std::{fs, path::Path};

#[derive(Clone, Copy)]
pub struct Target {
    arch: Architecture,
    apple_platform: Option<macho::Platform>,
    abi: &'static str,
}

pub fn target(platform: Platform, triple: &str) -> Result<Target> {
    use Architecture::{Aarch64, X86_64};
    let (arch, apple_platform, abi) = match (platform, triple) {
        (Platform::Ios, "aarch64-apple-ios") => (Aarch64, Some(macho::PLATFORM_IOS), ""),
        (Platform::Ios, "aarch64-apple-ios-sim") => {
            (Aarch64, Some(macho::PLATFORM_IOSSIMULATOR), "")
        }
        (Platform::Ios, "x86_64-apple-ios") => (X86_64, Some(macho::PLATFORM_IOSSIMULATOR), ""),
        (Platform::Ohos, "aarch64-unknown-linux-ohos") => (Aarch64, None, "arm64-v8a"),
        (Platform::Ohos, "x86_64-unknown-linux-ohos") => (X86_64, None, "x86_64"),
        _ => bail!("unsupported mobile target {triple}"),
    };
    Ok(Target {
        arch,
        apple_platform,
        abi,
    })
}

impl Target {
    pub fn library(self, id: &str, basename: &str) -> Result<String> {
        archive::safe_path(basename)?;
        ensure!(!basename.contains('/'), "expected native library basename");
        if self.apple_platform.is_some() {
            Ok(format!("Frameworks/{id}.framework/{id}"))
        } else {
            ensure!(
                basename.ends_with(".so"),
                "expected .so library: {basename}"
            );
            Ok(format!("libs/{}/{basename}", self.abi))
        }
    }

    pub fn validate_image(self, path: &Path, core: bool) -> Result<()> {
        let bytes = fs::read(path)?;
        let image = object::File::parse(bytes.as_slice())?;
        ensure!(
            image.architecture() == self.arch
                && image.kind() == ObjectKind::Dynamic
                && image.is_little_endian(),
            "wrong native library architecture or type: {}",
            path.display()
        );
        match (self.apple_platform, image) {
            (Some(platform), object::File::MachO64(image)) => {
                let endian = image.endian();
                let mut commands = image
                    .macho_header()
                    .load_commands(endian, image.data(), 0)?;
                let mut build_version = false;
                let mut install_name = None;
                let mut dependencies = Vec::new();
                while let Some(command) = commands.next()? {
                    if let Some((version, _)) = command.build_version(endian)? {
                        ensure!(
                            !build_version
                                && version.platform.get(endian) == platform
                                && version.minos.get(endian) <= macho::Version::new(16, 0, 0),
                            "wrong Mach-O platform or minimum OS"
                        );
                        build_version = true;
                    }
                    if command.cmd() == macho::LC_ID_DYLIB {
                        let id: &macho::DylibCommand<_> = command.data()?;
                        ensure!(install_name.is_none(), "duplicate Mach-O install name");
                        install_name =
                            Some(std::str::from_utf8(command.string(endian, id.dylib.name)?)?);
                    }
                    if let Some(dependency) = command.dylib()? {
                        dependencies.push(std::str::from_utf8(
                            command.string(endian, dependency.dylib.name)?,
                        )?);
                    }
                }
                ensure!(build_version, "missing Mach-O LC_BUILD_VERSION");
                for name in dependencies {
                    let system_path = ["/System/Library/", "/usr/lib/"]
                        .iter()
                        .find_map(|prefix| name.strip_prefix(prefix));
                    let own_framework = name.strip_prefix("@rpath/").is_some_and(|relative| {
                        relative.split_once('/').is_some_and(|(directory, binary)| {
                            directory.strip_suffix(".framework") == Some(binary)
                                && shinki_emu_metadata::is_core_id(binary)
                        }) && install_name == Some(name)
                    });
                    ensure!(
                        own_framework
                            || system_path.is_some_and(|path| archive::safe_path(path).is_ok()),
                        "non-system Mach-O dependency {name}"
                    );
                }
                for export in image.exports()? {
                    if export?.name()
                        == object::NameOrOrdinal::Name(b"_shinki_emu_query".as_slice())
                    {
                        return Ok(());
                    }
                }
                bail!("missing _shinki_emu_query export");
            }
            (None, object::File::Elf64(image)) => {
                if core {
                    for export in image.exports()? {
                        if export?.name()
                            == object::NameOrOrdinal::Name(b"shinki_emu_query".as_slice())
                        {
                            return Ok(());
                        }
                    }
                    bail!("missing shinki_emu_query export");
                }
                Ok(())
            }
            _ => {
                bail!("expected a thin Mach-O64 dylib or ELF64 shared object for the bundle target")
            }
        }
    }
}

pub fn write_plist(framework: &Path, id: &str, target: &str) -> Result<()> {
    let platform = if target == "aarch64-apple-ios" {
        "iPhoneOS"
    } else {
        "iPhoneSimulator"
    };
    fs::write(
        framework.join("Info.plist"),
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleIdentifier</key><string>org.shinkirou.shinkiemu.core.{id}</string>
    <key>CFBundleExecutable</key><string>{id}</string>
    <key>CFBundleName</key><string>{id}</string>
    <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
    <key>CFBundlePackageType</key><string>FMWK</string>
    <key>CFBundleShortVersionString</key><string>1.0</string>
    <key>CFBundleVersion</key><string>1</string>
    <key>CFBundleSupportedPlatforms</key><array><string>{platform}</string></array>
    <key>MinimumOSVersion</key><string>16.0</string>
</dict>
</plist>
"#
        ),
    )?;
    Ok(())
}
