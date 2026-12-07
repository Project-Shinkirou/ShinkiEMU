use super::*;
use object::{elf, macho};
use serde_json::json;

const IOS: &str = "aarch64-apple-ios";
const OHOS: &str = "aarch64-unknown-linux-ohos";
const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";
const SOURCE: &[u8] = b"fedcba9876543210fedcba9876543210fedcba98";

fn put(root: &Path, name: &str, data: impl AsRef<[u8]>) -> PathBuf {
    let file = root.join(name);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, data).unwrap();
    file
}

fn zip(root: &Path, platform: Platform, path: &Path) {
    archive::pack(root, platform, &mut fs::File::create(path).unwrap()).unwrap();
}

fn args(work: &Path, platform: Platform, triple: &str) -> Assemble {
    let base = tempfile::tempdir().unwrap();
    let receipt = Receipt::new(triple, "0.3.1", COMMIT, Selection::None, vec![]);
    put(
        base.path(),
        &format!("{}/{}", platform.root(), signed_bundle::FILE),
        serde_json::to_vec(&receipt).unwrap(),
    );
    match platform {
        Platform::Ios => {
            put(
                base.path(),
                &format!("{APP}/_CodeSignature/CodeResources"),
                b"stale",
            );
            put(
                base.path(),
                &format!("{APP}/embedded.mobileprovision"),
                b"old profile",
            );
        }
        Platform::Ohos => {
            put(
                base.path(),
                "module.json",
                br#"{"app":{"versionName":"0.3.1"}}"#,
            );
            put(base.path(), &format!("{RAW}/{MANIFEST}"), b"stale");
            put(base.path(), &format!("{RAW}/manager.txt"), b"base resource");
        }
    }
    let base_path = work.join(format!("base.{}", platform.extension()));
    zip(base.path(), platform, &base_path);
    Assemble {
        base: base_path,
        core: vec![],
        out: work.join(format!("out.{}", platform.extension())),
        replace: false,
        codesign_identity: None,
        ohos: signing::OhosOptions::default(),
    }
}

fn package(
    work: &Path,
    id: &str,
    triple: &str,
    library: &str,
    image: &[u8],
    extras: &[(&str, &[u8])],
) -> PathBuf {
    let root = work.join(format!("package-{}", fs::read_dir(work).unwrap().count()));
    let mut records = Vec::new();
    for (name, data) in [
        (library, image),
        ("source-commit.txt", SOURCE),
        ("licenses/NOTICE", b"notice" as &[u8]),
    ]
    .into_iter()
    .chain(extras.iter().copied())
    {
        let file = put(&root, name, data);
        records.push(json!({"path": name, "sha256": archive::digest(&file).unwrap()}));
    }
    put(
        &root,
        "core.json",
        serde_json::to_vec(&json!({
            "schema": shinki_emu_metadata::CORE_PACKAGE_V2_SCHEMA, "plugin_id": id,
            "library": library, "abi": shinki_emu_build::ABI, "version": "1.2.3",
            "runtime": {
                "display_name": "Synthetic Core", "target": triple, "android_context": "optional",
                "implementations": [{"plugin_id": "demo", "family_id": "fvp"}]
            },
            "files": records
        }))
        .unwrap(),
    );
    root
}

fn words(out: &mut Vec<u8>, words: &[u32]) {
    for word in words {
        out.extend(word.to_le_bytes());
    }
}

// A thin dylib with LC_BUILD_VERSION and an external absolute symbol in LC_SYMTAB.
fn macho_image(
    arch: macho::CpuType,
    platform: macho::Platform,
    minos: u32,
    symbol: &[u8],
) -> Vec<u8> {
    let mut bytes = Vec::new();
    words(
        &mut bytes,
        &[
            macho::MH_MAGIC_64,
            arch.0,
            0,
            macho::MH_DYLIB.0,
            2,
            48,
            0,
            0,
        ],
    );
    words(
        &mut bytes,
        &[macho::LC_BUILD_VERSION.0, 24, platform.0, minos, minos, 0],
    );
    words(
        &mut bytes,
        &[macho::LC_SYMTAB.0, 24, 80, 1, 96, (symbol.len() + 2) as u32],
    );
    words(&mut bytes, &[1, 0x03, 1, 0]); // N_ABS | N_EXT, value 1.
    bytes.push(0);
    bytes.extend(symbol);
    bytes.push(0);
    bytes
}

// Minimal ELF64 ET_DYN with a defined global function in a dynamic symbol table.
fn elf_image(arch: elf::Machine, token: u8) -> Vec<u8> {
    let mut bytes = b"\x7fELF\x02\x01\x01".to_vec();
    bytes.resize(16, 0);
    bytes.extend(elf::ET_DYN.0.to_le_bytes());
    bytes.extend(arch.0.to_le_bytes());
    words(&mut bytes, &[1, 0, 0, 0, 0, 64, 0, 0]);
    for value in [64u16, 56, 0, 64, 4, 1] {
        bytes.extend(value.to_le_bytes());
    }
    bytes.resize(128, 0); // Null section.
    let names = b"\0shinki_emu_query\0";
    let strings_offset = 256 + 64 + 48;
    // SHT_STRTAB, SHT_DYNSYM, SHT_PROGBITS.
    words(
        &mut bytes,
        &[
            0,
            elf::SHT_STRTAB.0,
            0,
            0,
            0,
            0,
            strings_offset,
            0,
            names.len() as u32,
            0,
            0,
            0,
            1,
            0,
            0,
            0,
        ],
    );
    words(
        &mut bytes,
        &[
            0,
            elf::SHT_DYNSYM.0,
            0,
            0,
            0,
            0,
            320,
            0,
            48,
            0,
            1,
            1,
            8,
            0,
            24,
            0,
        ],
    );
    words(
        &mut bytes,
        &[
            0,
            elf::SHT_PROGBITS.0,
            6,
            0,
            1,
            0,
            strings_offset + names.len() as u32,
            0,
            1,
            0,
            0,
            0,
            1,
            0,
            0,
            0,
        ],
    );
    bytes.resize(344, 0);
    words(&mut bytes, &[1, 0x0003_0012, 1, 0, 1, 0]);
    bytes.extend(names);
    bytes.push(token);
    bytes
}

fn ios_image() -> Vec<u8> {
    macho_image(
        macho::CPU_TYPE_ARM64,
        macho::PLATFORM_IOS,
        0x0010_0000,
        b"_shinki_emu_query",
    )
}

fn checked_tree(args: &Assemble) -> tempfile::TempDir {
    assemble(args).unwrap();
    let tree = archive::unpack(&args.out, false).unwrap();
    verify_tree(tree.path()).unwrap();
    tree
}

#[test]
fn ios_roundtrip_zip_and_directory() {
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    let mut args = args(root, Platform::Ios, IOS);
    let one = package(root, "demo", IOS, "original.dylib", &ios_image(), &[]);
    let zipped = root.join("core.zip");
    zip(&one, Platform::Ios, &zipped);
    args.core = vec![
        zipped,
        package(root, "second", IOS, "another.dylib", &ios_image(), &[]),
    ];
    let tree = checked_tree(&args);
    let (_, receipt) = read_bundle(tree.path()).unwrap();
    assert_eq!(receipt.source_commit, COMMIT);
    assert_eq!(receipt.version, "0.3.1");
    assert_eq!(receipt.bundled_cores, Selection::Configured);
    let first = &receipt.cores[0];
    assert_eq!(first.library, "Frameworks/demo.framework/demo");
    let app = tree.path().join(APP);
    assert!(!app.join("embedded.mobileprovision").exists());
    assert!(!app.join("_CodeSignature").exists());
    let plist = fs::read_to_string(app.join("Frameworks/demo.framework/Info.plist")).unwrap();
    assert!(plist.contains("org.shinkirou.shinkiemu.core.demo") && plist.contains("FMWK"));
    let sidecar: Sidecar = archive::read_json(&app.join(first.manifest())).unwrap();
    assert_eq!(sidecar.library, "demo");
    assert_eq!(
        fs::read(app.join("cores/demo/source-commit.txt")).unwrap(),
        SOURCE
    );
    assert!(assemble(&args).is_err());
    args.replace = true;
    assemble(&args).unwrap();
    put(&app, "cores/demo/licenses/NOTICE", b"modified");
    assert!(verify_tree(tree.path()).is_err());
}

#[test]
fn ios_rejects_invalid_core_packages() {
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    let mut args = args(root, Platform::Ios, IOS);
    let core = |id, triple| package(root, id, triple, "demo.dylib", &ios_image(), &[]);
    args.core = vec![core("demo", "aarch64-apple-ios-sim")];
    assert!(format!("{:#}", assemble(&args).unwrap_err()).contains("wrong core target"));
    let wrong_abi = core("demo", IOS);
    let mut manifest: Sidecar = archive::read_json(&wrong_abi.join("core.json")).unwrap();
    manifest.abi = "wrong-abi".into();
    put(
        &wrong_abi,
        "core.json",
        serde_json::to_vec(&manifest).unwrap(),
    );
    args.core = vec![wrong_abi];
    assert!(format!("{:#}", assemble(&args).unwrap_err()).contains("wrong core ABI"));
    let bad_hash = core("demo", IOS);
    put(&bad_hash, "licenses/NOTICE", b"tampered");
    args.core = vec![bad_hash];
    assert!(format!("{:#}", assemble(&args).unwrap_err()).contains("wrong file digest"));
    args.core = vec![core("Demo", IOS), core("demo", IOS)];
    assert!(format!("{:#}", assemble(&args).unwrap_err()).contains("duplicate plugin_id"));
    let unsafe_path = core("demo", IOS);
    let mut manifest: Sidecar = archive::read_json(&unsafe_path.join("core.json")).unwrap();
    manifest.files[1].path = "../source-commit.txt".into();
    put(
        &unsafe_path,
        "core.json",
        serde_json::to_vec(&manifest).unwrap(),
    );
    args.core = vec![unsafe_path];
    assert!(format!("{:#}", assemble(&args).unwrap_err()).contains("unsafe path"));
    assert!(!args.out.exists());
}

#[test]
fn ios_native_target_and_export_checks() {
    let target = native::target(Platform::Ios, IOS).unwrap();
    let work = tempfile::tempdir().unwrap();
    for (arch, platform, minos, symbol) in [
        (
            macho::CPU_TYPE_X86_64,
            macho::PLATFORM_IOS,
            0x0010_0000,
            b"_shinki_emu_query".as_slice(),
        ),
        (
            macho::CPU_TYPE_ARM64,
            macho::PLATFORM_IOSSIMULATOR,
            0x0010_0000,
            b"_shinki_emu_query",
        ),
        (
            macho::CPU_TYPE_ARM64,
            macho::PLATFORM_IOS,
            0x0010_0100,
            b"_shinki_emu_query",
        ),
        (
            macho::CPU_TYPE_ARM64,
            macho::PLATFORM_IOS,
            0x0010_0000,
            b"_another_symbol",
        ),
    ] {
        let image = put(
            work.path(),
            "native",
            macho_image(arch, platform, minos, symbol),
        );
        assert!(target.validate_image(&image, true).is_err());
    }
}

#[test]
fn ohos_roundtrip_dedup_manifest_and_receipt() {
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    let mut args = args(root, Platform::Ohos, OHOS);
    let image = elf_image(elf::EM_AARCH64, 0);
    let deps = [("native/libc++_shared.so", image.as_slice())];
    args.core = vec![
        package(root, "demo", OHOS, "demo.so", &image, &deps),
        package(root, "second", OHOS, "second.so", &image, &deps),
    ];
    let tree = checked_tree(&args);
    let root = tree.path();
    let (_, receipt) = read_bundle(root).unwrap();
    let bundled = root.join(RAW);
    assert_eq!(
        receipt,
        Receipt::new(
            OHOS,
            "0.3.1",
            COMMIT,
            Selection::Configured,
            ["demo", "second"]
                .map(|id| {
                    let library = format!("libs/arm64-v8a/{id}.so");
                    let manifest = format!("cores/{id}/core.json");
                    Core {
                        package_id: id.into(),
                        sha256: archive::digest(&root.join(&library)).unwrap(),
                        library,
                        manifest_sha256: archive::digest(&bundled.join(manifest)).unwrap(),
                    }
                })
                .into()
        )
    );
    assert_eq!(
        fs::read_dir(root.join("libs/arm64-v8a")).unwrap().count(),
        3
    );
    let sidecar: Sidecar = archive::read_json(&bundled.join("cores/demo/core.json")).unwrap();
    assert_eq!(sidecar.library, "demo.so");
    assert!(
        !sidecar
            .files
            .iter()
            .any(|file| file.path.contains("libc++"))
    );
    assert_eq!(
        fs::read_to_string(bundled.join(MANIFEST)).unwrap(),
        concat!(
            "cores/demo/core.json\ncores/demo/licenses/NOTICE\ncores/demo/native-dependencies.json\ncores/demo/source-commit.txt\n",
            "cores/second/core.json\ncores/second/licenses/NOTICE\ncores/second/native-dependencies.json\ncores/second/source-commit.txt\n",
            "manager.txt\n"
        )
    );
    let dep = root.join("libs/arm64-v8a/libc++_shared.so");
    fs::write(&dep, elf_image(elf::EM_AARCH64, 1)).unwrap();
    assert!(
        verify_tree(root)
            .unwrap_err()
            .to_string()
            .contains("native dependency digest")
    );
    fs::write(dep, &image).unwrap();
    let library = root.join(&receipt.cores[0].library);
    fs::write(&library, elf_image(elf::EM_AARCH64, 1)).unwrap();
    assert!(verify_tree(root).is_err());
    fs::write(library, &image).unwrap();
    let sidecar = bundled.join(receipt.cores[0].manifest());
    let mut bytes = fs::read(&sidecar).unwrap();
    bytes.push(b' ');
    fs::write(sidecar, bytes).unwrap();
    assert!(
        verify_tree(root)
            .unwrap_err()
            .to_string()
            .contains("sidecar digest")
    );
}

#[test]
fn ohos_rejects_library_conflicts_and_wrong_architecture() {
    let work = tempfile::tempdir().unwrap();
    let root = work.path();
    let mut args = args(root, Platform::Ohos, OHOS);
    let image = elf_image(elf::EM_AARCH64, 0);
    let conflicting = elf_image(elf::EM_AARCH64, 1);
    args.core = vec![
        package(
            root,
            "demo",
            OHOS,
            "demo.so",
            &image,
            &[("common.so", &image)],
        ),
        package(
            root,
            "second",
            OHOS,
            "second.so",
            &image,
            &[("common.so", &conflicting)],
        ),
    ];
    assert!(format!("{:#}", assemble(&args).unwrap_err()).contains("conflicting native library"));
    args.core = vec![package(
        root,
        "demo",
        OHOS,
        "demo.so",
        &elf_image(elf::EM_X86_64, 0),
        &[],
    )];
    assert!(
        format!("{:#}", assemble(&args).unwrap_err()).contains("wrong native library architecture")
    );
    assert!(!args.out.exists());
}

#[test]
fn zero_core_assembly_preserves_explicit_empty_receipt() {
    let work = tempfile::tempdir().unwrap();
    for (platform, triple) in [(Platform::Ios, IOS), (Platform::Ohos, OHOS)] {
        let tree = checked_tree(&args(work.path(), platform, triple));
        let (_, receipt) = read_bundle(tree.path()).unwrap();
        assert_eq!(receipt.bundled_cores, Selection::None);
        assert!(receipt.cores.is_empty());
    }
}

#[test]
fn signing_options_require_a_complete_configuration() {
    let parse = |extra: &[&str]| {
        let mut argv = vec![
            "shinki-pack",
            "assemble",
            "--base",
            "base.hap",
            "--out",
            "out.hap",
        ];
        argv.extend_from_slice(extra);
        Cli::try_parse_from(argv)
    };
    assert!(parse(&["--ohos-sign-tool", "sign.jar"]).is_err());
    assert!(parse(&["--ohos-java", "java"]).is_err());
    let cli = parse(&[
        "--ohos-sign-tool",
        "sign.jar",
        "--ohos-java",
        "java",
        "--ohos-keystore",
        "app.p12",
        "--ohos-keystore-pwd",
        "store",
        "--ohos-key-alias",
        "app",
        "--ohos-key-pwd",
        "key",
        "--ohos-cert",
        "app.cer",
        "--ohos-profile",
        "profile.p7b",
    ])
    .unwrap();
    let Action::Assemble(options) = cli.command else {
        panic!("expected assemble")
    };
    assert!(options.ohos.config().unwrap().is_some());
    assert!(parse(&["--codesign-identity", "-"]).is_ok());
}

#[test]
fn core_zip_paths_reject_traversal_and_case_aliases() {
    let work = tempfile::tempdir().unwrap();
    for names in [
        ["../outside", "safe"],
        ["Nested/foo", "nested/bar"],
        ["dir", "dir/nested"],
    ] {
        let path = work.path().join("bad.zip");
        let mut zip = zip::ZipWriter::new(fs::File::create(&path).unwrap());
        for name in names {
            zip.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
        }
        zip.finish().unwrap();
        assert!(archive::unpack(&path, true).is_err(), "accepted {names:?}");
    }
}
