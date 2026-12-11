use super::*;
use crate::core_package::tests::host_test_library;
use shinki_emu_metadata::AndroidContext;
use zip::write::SimpleFileOptions;

const ONE: &str = "shinki_emu_fixture";
const TWO: &str = "shinki_emu_renamed";
const PACKAGE: &str = "new.example";
const LOGICAL: &str = "new.example.logic";

struct Fixture {
    _root: tempfile::TempDir,
    cores: PathBuf,
    archive: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let cores = root.path().join("cores");
        let archive = root.path().join("core.zip");
        Self {
            _root: root,
            cores,
            archive,
        }
    }

    fn write(&self, manifest: &CoreManifestV2, library: &[u8], extra: &[(&str, &[u8])]) {
        let bytes = serde_json::to_vec(manifest).unwrap();
        self.write_raw(&manifest.library, library, &bytes, extra);
    }

    fn write_raw(&self, library: &str, payload: &[u8], manifest: &[u8], extra: &[(&str, &[u8])]) {
        let mut writer = zip::ZipWriter::new(fs::File::create(&self.archive).unwrap());
        for (path, data) in [(library, payload), (CORE_MANIFEST, manifest)]
            .into_iter()
            .chain(extra.iter().copied())
        {
            writer
                .start_file(path, SimpleFileOptions::default())
                .unwrap();
            writer.write_all(data).unwrap();
        }
        writer.finish().unwrap();
    }

    fn stage(
        &self,
        source: InstallSource,
        intent: InstallIntent,
        entry: Option<&CoreManifestV2>,
    ) -> Result<CorePackageV2, String> {
        let bytes = fs::read(&self.archive).unwrap();
        let hash = sha256_hex(&bytes);
        let expected = entry.map(|entry| ExpectedReleaseV2 {
            plugin_id: &entry.plugin_id,
            version: &entry.version,
            identity: entry.identity.as_ref(),
            runtime: &entry.runtime,
            sha256: &hash,
            size: bytes.len() as u64,
        });
        stage_package_v2(&self.archive, &self.cores, source, intent, expected)
    }

    fn local(&self) -> Result<CorePackageV2, String> {
        self.stage(InstallSource::Local, InstallIntent::Install, None)
    }

    fn replace(
        &self,
        installed: Option<&InstallReceipt>,
        pending: Option<&InstallReceipt>,
    ) -> InstallIntent {
        let hash = sha256_hex(&fs::read(&self.archive).unwrap());
        InstallIntent::Replace(ReplacementConsent::new(&hash, installed, pending))
    }

    fn pending(&self, stem: &str) -> PathBuf {
        self.cores.join(PENDING).join(stem)
    }
}

fn manifest(stem: &str, version: &str, library: &[u8]) -> CoreManifestV2 {
    let library_name = format!("{stem}.{}", std::env::consts::DLL_EXTENSION);
    CoreManifestV2 {
        schema: CORE_PACKAGE_V2_SCHEMA.into(),
        plugin_id: PACKAGE.into(),
        library: library_name.clone(),
        version: version.into(),
        identity: None,
        abi: INDEPENDENT_FAMILY_ABI_FINGERPRINT.into(),
        files: vec![CoreFile {
            path: library_name,
            sha256: sha256_hex(library),
        }],
        runtime: RuntimeDescriptor {
            display_name: "Unknown package, known family".into(),
            target: env!("SHINKI_EMU_BUILD_TARGET").into(),
            android_context: AndroidContext::Optional,
            implementations: vec![CoreImplementation {
                plugin_id: LOGICAL.into(),
                family_id: "fvp".into(),
            }],
        },
    }
}

fn reject(result: Result<CorePackageV2, String>, code: &str) {
    let error = result.unwrap_err();
    assert!(error.starts_with(code), "expected {code}, got {error}");
}

#[test]
fn receipt_binds_manifest_bytes_slot_and_exact_payload() {
    let f = Fixture::new();
    let library = host_test_library();
    let mut value = manifest(ONE, "0.2.0", &library);
    value.runtime.implementations.push(CoreImplementation {
        plugin_id: "new.example.zz".into(),
        family_id: "unknown-engine".into(),
    });
    f.write(&value, &library, &[]);
    let package = f.local().unwrap();
    assert_eq!(package.receipt.source, InstallSource::Local);
    assert_eq!(
        package
            .manifest
            .known_implementations()
            .map(|row| row.plugin_id.as_str())
            .collect::<Vec<_>>(),
        [LOGICAL]
    );
    assert_eq!(package.manifest.runtime.implementations.len(), 2);
    let staged = f.pending(ONE);
    let sidecar = staged.join(CORE_MANIFEST);
    let bytes = fs::read(&sidecar).unwrap();
    fs::write(&sidecar, serde_json::to_vec_pretty(&value).unwrap()).unwrap();
    reject(read_package_v2(&staged), RECEIPT_ERROR);
    assert_eq!(apply_pending_v2(&f.cores).len(), 1);
    fs::write(sidecar, bytes).unwrap();
    let moved = f.pending(TWO);
    fs::rename(&staged, &moved).unwrap();
    reject(read_package_v2(&moved), RECEIPT_ERROR);
    fs::rename(moved, &staged).unwrap();
    fs::write(staged.join("unlisted.dll"), b"unexpected dependency").unwrap();
    assert_eq!(apply_pending_v2(&f.cores).len(), 1);
    fs::remove_file(staged.join("unlisted.dll")).unwrap();
    assert!(apply_pending_v2(&f.cores).is_empty());
    let live = f.cores.join(ONE);
    assert!(verify_package_v2(&live, &package).is_ok());
    fs::write(live.join(&value.library), b"modified").unwrap();
    assert!(
        verify_package_v2(&live, &package)
            .unwrap_err()
            .contains("HASH_MISMATCH")
    );
}

#[test]
fn strict_manifest_rejects_unknown_family_malformed_descriptor_and_wrong_target() {
    let f = Fixture::new();
    let library = host_test_library();
    let value = manifest(ONE, "0.2.0", &library);
    let mut bad = value.clone();
    bad.runtime.implementations[0].family_id = "unknown-engine".into();
    f.write(&bad, &library, &[]);
    reject(f.local(), "SHINKI_EMU_CORE_PACKAGE_UNKNOWN_FAMILY");
    bad = value.clone();
    bad.runtime
        .implementations
        .push(bad.runtime.implementations[0].clone());
    f.write(&bad, &library, &[]);
    reject(f.local(), MANIFEST_ERROR);
    bad = value.clone();
    bad.plugin_id = "NUL.bad".into();
    f.write(&bad, &library, &[]);
    reject(f.local(), MANIFEST_ERROR);
    bad = value.clone();
    bad.runtime.target = if value.runtime.target == "x86_64-linux-android" {
        "x86_64-unknown-linux-gnu".into()
    } else {
        "x86_64-linux-android".into()
    };
    f.write(&bad, &library, &[]);
    reject(f.local(), "SHINKI_EMU_CORE_PACKAGE_TARGET");
    bad = value.clone();
    bad.schema = CORE_PACKAGE_SCHEMA.into();
    f.write(&bad, &library, &[]);
    reject(f.local(), MANIFEST_ERROR);
    let bytes = serde_json::to_string(&value).unwrap().replacen(
        "\"family_id\":",
        "\"family_id\":\"fvp\",\"family_id\":",
        1,
    );
    f.write_raw(&value.library, &library, bytes.as_bytes(), &[]);
    reject(f.local(), MANIFEST_ERROR);
    assert!(pending_entries(&f.cores).unwrap().is_empty());
}

#[test]
fn rejects_non_library_headers_and_wrong_machine() {
    let f = Fixture::new();
    let text = b"no executable header";
    f.write(&manifest(ONE, "0.2.0", text), text, &[]);
    reject(f.local(), "SHINKI_EMU_CORE_PACKAGE_TARGET");
    let mut library = host_test_library();
    let arm = cfg!(target_arch = "aarch64");
    match std::env::consts::DLL_EXTENSION {
        "dll" => library[0x84..0x86]
            .copy_from_slice(&(if arm { 0x8664u16 } else { 0xaa64 }).to_le_bytes()),
        "so" => library[18..20].copy_from_slice(&(if arm { 62u16 } else { 183 }).to_le_bytes()),
        "dylib" => library[4..8]
            .copy_from_slice(&(if arm { 0x0100_0007u32 } else { 0x0100_000c }).to_le_bytes()),
        extension => panic!("unexpected library extension: {extension}"),
    };
    f.write(&manifest(ONE, "0.2.0", &library), &library, &[]);
    reject(f.local(), "SHINKI_EMU_CORE_PACKAGE_TARGET");
    assert!(pending_entries(&f.cores).unwrap().is_empty());
}

#[test]
fn rejects_reserved_receipt_files_and_portable_aliases_even_with_matching_hashes() {
    let f = Fixture::new();
    let library = host_test_library();
    for (paths, code) in [
        (vec![INSTALL_RECEIPT], RECEIPT_ERROR),
        (vec!["INSTALL-RECEIPT.JSON/data"], RECEIPT_ERROR),
        (
            vec!["assets/file", "Assets/other"],
            "SHINKI_EMU_CORE_PACKAGE_DUPLICATE",
        ),
        (
            vec!["assets/file", "assets"],
            "SHINKI_EMU_CORE_PACKAGE_DUPLICATE",
        ),
        (vec!["licenses/CON.txt"], "SHINKI_EMU_CORE_PACKAGE_PATH"),
        (vec!["licenses /notice.txt"], "SHINKI_EMU_CORE_PACKAGE_PATH"),
    ] {
        let mut data = manifest(ONE, "0.2.0", &library);
        let extra = paths
            .iter()
            .map(|path| (*path, b"listed".as_slice()))
            .collect::<Vec<_>>();
        data.files
            .extend(extra.iter().map(|(path, bytes)| CoreFile {
                path: (*path).into(),
                sha256: sha256_hex(bytes),
            }));
        f.write(&data, &library, &extra);
        reject(f.local(), code);
    }
    let data = manifest(ONE, "0.2.0", &library);
    f.write(
        &data,
        &library,
        &[(INSTALL_RECEIPT, br#"{"source":"official"}"#)],
    );
    reject(f.local(), RECEIPT_ERROR);
    assert!(pending_entries(&f.cores).unwrap().is_empty());
}

#[test]
fn remote_expectations_compare_full_descriptor_and_exact_archive() {
    let f = Fixture::new();
    let library = host_test_library();
    let data = manifest(ONE, "0.2.0", &library);
    f.write(&data, &library, &[]);
    let mut expected = data.clone();
    expected.runtime.display_name = "Other".into();
    reject(
        f.stage(
            InstallSource::Official,
            InstallIntent::Install,
            Some(&expected),
        ),
        MANIFEST_ERROR,
    );
    reject(
        f.stage(InstallSource::Official, InstallIntent::Install, None),
        SOURCE_ERROR,
    );
    reject(
        f.stage(InstallSource::Local, InstallIntent::Install, Some(&data)),
        SOURCE_ERROR,
    );
    let bytes = fs::read(&f.archive).unwrap();
    reject(
        stage_package_v2(
            &f.archive,
            &f.cores,
            InstallSource::Official,
            InstallIntent::Install,
            Some(ExpectedReleaseV2 {
                plugin_id: PACKAGE,
                version: &data.version,
                identity: None,
                runtime: &data.runtime,
                sha256: &"0".repeat(64),
                size: bytes.len() as u64,
            }),
        ),
        "SHINKI_EMU_CORE_PACKAGE_HASH_MISMATCH",
    );
    let local = f.local().unwrap();
    assert_eq!(local.receipt.source, InstallSource::Local);
    assert_eq!(local.receipt.archive_sha256, sha256_hex(&bytes));
    assert_eq!(f.local().unwrap().receipt, local.receipt);
    reject(
        f.stage(InstallSource::Official, InstallIntent::Install, Some(&data)),
        REPLACE_REQUIRED,
    );
}

#[test]
fn same_source_updates_advance_version_and_can_move_slot() {
    let f = Fixture::new();
    let library = host_test_library();
    let one = manifest(ONE, "1.0.0+first", &library);
    let two = manifest(TWO, "1.1.0", &library);
    let a = InstallSource::third_party("https://EXAMPLE.com:443/cores/a").unwrap();
    let b = InstallSource::third_party("https://example.com/cores/b/").unwrap();
    assert_eq!(
        a,
        InstallSource::ThirdParty("https://example.com/cores/a/".into())
    );
    f.write(&one, &library, &[]);
    f.stage(a.clone(), InstallIntent::Install, Some(&one))
        .unwrap();
    assert!(apply_pending_v2(&f.cores).is_empty());
    let live = read_package_v2(&f.cores.join(ONE)).unwrap();
    f.write(&two, &library, &[]);
    reject(
        f.stage(b, InstallIntent::Install, Some(&two)),
        REPLACE_REQUIRED,
    );
    let semver_alias = manifest(TWO, "1.0.0+repacked", &library);
    f.write(&semver_alias, &library, &[]);
    reject(
        f.stage(a.clone(), InstallIntent::Install, Some(&semver_alias)),
        NOT_NEWER,
    );
    f.write(&two, &library, &[]);
    let pending = f
        .stage(a.clone(), InstallIntent::Install, Some(&two))
        .unwrap();
    let spoof = manifest(TWO, "1.0.0+rebuilt", &library);
    f.write(&spoof, &library, &[]);
    reject(
        f.stage(
            a.clone(),
            f.replace(Some(&live.receipt), Some(&pending.receipt)),
            Some(&spoof),
        ),
        NOT_NEWER,
    );
    assert!(apply_pending_v2(&f.cores).is_empty());
    assert!(!f.cores.join(ONE).exists());
    let installed = read_package_v2(&f.cores.join(TWO)).unwrap();
    assert_eq!(installed.manifest.version, "1.1.0");
    assert_eq!(installed.receipt.source, a);
}

#[test]
fn changed_identity_at_same_sequence_cannot_replace_from_same_source() {
    use shinki_emu_metadata::{AdapterIdentity, UpstreamIdentity, UpstreamRefKind};

    let f = Fixture::new();
    let library = host_test_library();
    let release = |sequence, adapter_commit: &str| {
        let identity = CoreIdentity {
            upstream: UpstreamIdentity {
                repo: "https://github.com/example/engine".into(),
                ref_kind: UpstreamRefKind::Branch,
                ref_name: "stable".into(),
                commit: "a".repeat(40),
            },
            adapter: AdapterIdentity {
                repo: "https://github.com/Project-Shinkirou/engine".into(),
                branch: "shinki".into(),
                commit: adapter_commit.repeat(40),
            },
            release_sequence: sequence,
        };
        let mut manifest = manifest(ONE, &identity.version(), &library);
        manifest.identity = Some(identity);
        manifest
    };
    let first = release(4, "b");
    f.write(&first, &library, &[]);
    f.stage(
        InstallSource::Official,
        InstallIntent::Install,
        Some(&first),
    )
    .unwrap();
    assert!(apply_pending_v2(&f.cores).is_empty());

    let edited = release(4, "c");
    f.write(&edited, &library, &[]);
    reject(
        f.stage(
            InstallSource::Official,
            InstallIntent::Install,
            Some(&edited),
        ),
        NOT_NEWER,
    );

    let next = release(5, "c");
    f.write(&next, &library, &[]);
    f.stage(InstallSource::Official, InstallIntent::Install, Some(&next))
        .unwrap();
    assert!(apply_pending_v2(&f.cores).is_empty());
    assert_eq!(
        read_package_v2(&f.cores.join(ONE))
            .unwrap()
            .manifest
            .identity,
        next.identity
    );
}

#[test]
fn receipts_reject_noncanonical_and_official_alias_sources() {
    let f = Fixture::new();
    let library = host_test_library();
    let data = manifest(ONE, "1.0.0", &library);
    f.write(&data, &library, &[]);
    let mut package = f.local().unwrap();
    for url in [
        "https://EXAMPLE.com:443/path",
        shinki_emu_metadata::OFFICIAL_CORE_REPOSITORY,
    ] {
        package.receipt.source = InstallSource::ThirdParty(url.into());
        fs::write(
            f.pending(ONE).join(INSTALL_RECEIPT),
            serde_json::to_vec(&package.receipt).unwrap(),
        )
        .unwrap();
        reject(read_package_v2(&f.pending(ONE)), SOURCE_ERROR);
    }
}

#[test]
fn local_changes_require_replacement_and_different_packages_cannot_take_logical_ids_or_slots() {
    let f = Fixture::new();
    let library = host_test_library();
    let old = manifest(ONE, "1.0.0", &library);
    f.write(&old, &library, &[]);
    let live = f.local().unwrap();
    assert!(apply_pending_v2(&f.cores).is_empty());
    let mut new = manifest(TWO, "2.0.0", &library);
    f.write(&new, &library, &[]);
    reject(f.local(), REPLACE_REQUIRED);
    new.plugin_id = "different.package".into();
    f.write(&new, &library, &[]);
    reject(
        f.stage(
            InstallSource::Local,
            f.replace(Some(&live.receipt), None),
            None,
        ),
        COLLISION,
    );
    new.plugin_id = LOGICAL.into();
    new.runtime.implementations[0].plugin_id = "different.logic".into();
    f.write(&new, &library, &[]);
    reject(f.local(), COLLISION);
    new = manifest(&ONE.to_ascii_uppercase(), "2.0.0", &library);
    new.plugin_id = "different.package".into();
    new.runtime.implementations[0].plugin_id = "different.logic".into();
    f.write(&new, &library, &[]);
    reject(
        f.stage(
            InstallSource::Local,
            f.replace(Some(&live.receipt), None),
            None,
        ),
        COLLISION,
    );
    f.write(&old, &library, &[]);
    let new = f
        .stage(
            InstallSource::Official,
            f.replace(Some(&live.receipt), None),
            Some(&old),
        )
        .unwrap();
    assert!(apply_pending_v2(&f.cores).is_empty());
    assert_eq!(
        read_package_v2(&f.cores.join(ONE)).unwrap().receipt,
        new.receipt
    );
}

#[test]
fn startup_rechecks_collision_and_recovers_interrupted_rename() {
    let f = Fixture::new();
    let library = host_test_library();
    let one = manifest(ONE, "1.0.0", &library);
    let two = manifest(TWO, "2.0.0", &library);
    f.write(&one, &library, &[]);
    let live = f.local().unwrap();
    assert!(apply_pending_v2(&f.cores).is_empty());
    f.write(&two, &library, &[]);
    let pending = f
        .stage(
            InstallSource::Local,
            f.replace(Some(&live.receipt), None),
            None,
        )
        .unwrap();
    let journal = f.pending(JOURNAL);
    fs::create_dir(&journal).unwrap();
    let record = Promotion {
        previous: (&live.receipt).into(),
        incoming: (&pending.receipt).into(),
    };
    fs::write(
        journal.join(MOVE_RECORD),
        serde_json::to_vec(&record).unwrap(),
    )
    .unwrap();
    fs::rename(f.cores.join(ONE), journal.join(PREVIOUS)).unwrap();
    // Simulated failed promotion: a new slot obstruction appeared after staging.
    fs::create_dir(f.cores.join(TWO)).unwrap();
    let failures = apply_pending_v2(&f.cores);
    assert_eq!(failures.len(), 1);
    assert!(failures[0].1.starts_with(COLLISION));
    assert_eq!(
        read_package_v2(&f.cores.join(ONE)).unwrap().receipt,
        live.receipt
    );
    assert_eq!(
        read_package_v2(&f.pending(TWO)).unwrap().receipt,
        pending.receipt
    );
    assert!(!journal.exists());
    fs::remove_dir(f.cores.join(TWO)).unwrap();
    assert!(apply_pending_v2(&f.cores).is_empty());
    assert!(!f.cores.join(ONE).exists());
}

#[test]
fn startup_restores_previous_install_if_interrupted_commit_has_invalid_payload() {
    let f = Fixture::new();
    let library = host_test_library();
    let one = manifest(ONE, "1.0.0", &library);
    let two = manifest(ONE, "2.0.0", &library);
    f.write(&one, &library, &[]);
    let old = f.local().unwrap();
    assert!(apply_pending_v2(&f.cores).is_empty());
    f.write(&two, &library, &[]);
    let new = f
        .stage(
            InstallSource::Local,
            f.replace(Some(&old.receipt), None),
            None,
        )
        .unwrap();
    let journal = f.pending(JOURNAL);
    let live = f.cores.join(ONE);
    fs::create_dir(&journal).unwrap();
    let record = Promotion {
        previous: (&old.receipt).into(),
        incoming: (&new.receipt).into(),
    };
    fs::write(
        journal.join(MOVE_RECORD),
        serde_json::to_vec(&record).unwrap(),
    )
    .unwrap();
    fs::rename(&live, journal.join(PREVIOUS)).unwrap();
    fs::rename(f.pending(ONE), &live).unwrap();
    fs::write(live.join(&two.library), b"modified after move").unwrap();

    let failures = apply_pending_v2(&f.cores);
    assert_eq!(failures.len(), 1);
    assert!(failures[0].1.contains("HASH_MISMATCH"));
    assert_eq!(read_package_v2(&live).unwrap().receipt, old.receipt);
    assert_eq!(
        read_package_v2(&f.pending(ONE)).unwrap().receipt,
        new.receipt
    );
    assert!(!journal.exists());
}

#[test]
fn unreceipted_directories_are_neither_adopted_nor_displaced() {
    let f = Fixture::new();
    let library = host_test_library();
    let data = manifest(ONE, "1.0.0", &library);
    let live = f.cores.join(ONE);
    fs::create_dir_all(&live).unwrap();
    fs::write(live.join(CORE_MANIFEST), serde_json::to_vec(&data).unwrap()).unwrap();
    fs::write(live.join(&data.library), &library).unwrap();
    reject(read_package_v2(&live), RECEIPT_ERROR);
    f.write(&data, &library, &[]);
    reject(
        f.stage(InstallSource::Local, f.replace(None, None), None),
        COLLISION,
    );
    mark_removal(&f.cores, ONE).unwrap();
    assert!(apply_pending_v2(&f.cores).is_empty());
    assert!(!live.exists());
    f.local().unwrap();
}

#[test]
fn invalid_pending_payload_preserves_both_live_and_staged_install() {
    let f = Fixture::new();
    let library = host_test_library();
    let one = manifest(ONE, "1.0.0", &library);
    let two = manifest(ONE, "2.0.0", &library);
    f.write(&one, &library, &[]);
    let old = f.local().unwrap();
    assert!(apply_pending_v2(&f.cores).is_empty());
    f.write(&two, &library, &[]);
    let candidate = f
        .stage(
            InstallSource::Local,
            f.replace(Some(&old.receipt), None),
            None,
        )
        .unwrap();
    fs::write(f.pending(ONE).join(&two.library), b"modified").unwrap();
    let errors = apply_pending_v2(&f.cores);
    assert_eq!(errors.len(), 1);
    assert!(errors[0].1.contains("HASH_MISMATCH"));
    assert_eq!(
        read_package_v2(&f.cores.join(ONE)).unwrap().receipt,
        old.receipt
    );
    assert_eq!(
        read_package_v2(&f.pending(ONE)).unwrap().receipt,
        candidate.receipt
    );
}

#[test]
fn previewed_install_cannot_stage_a_different_archive() {
    let f = Fixture::new();
    let library = host_test_library();
    let original = manifest(ONE, "1.0.0", &library);
    f.write(&original, &library, &[]);
    let original_zip = fs::read(&f.archive).unwrap();
    let preview = preview_local_package_v2(&f.archive, &f.cores).unwrap();
    let intent = InstallIntent::InstallPreviewed(preview.archive_sha256);
    let mut swapped = manifest(TWO, "2.0.0", &library);
    swapped.plugin_id = "other.package".into();
    f.write(&swapped, &library, &[]);
    reject(
        f.stage(InstallSource::Local, intent.clone(), None),
        "SHINKI_EMU_CORE_PACKAGE_HASH_MISMATCH",
    );
    assert!(pending_entries(&f.cores).unwrap().is_empty());
    fs::write(&f.archive, original_zip).unwrap();
    assert_eq!(
        f.stage(InstallSource::Local, intent, None)
            .unwrap()
            .manifest,
        original
    );
}

#[test]
fn replacement_consent_expires_if_archive_or_current_install_changes() {
    let f = Fixture::new();
    let library = host_test_library();
    let one = manifest(ONE, "1.0.0", &library);
    let two = manifest(TWO, "2.0.0", &library);
    f.write(&two, &library, &[]);
    let preview = preview_local_package_v2(&f.archive, &f.cores).unwrap();
    assert_eq!(preview.manifest, two);
    assert!(pending_entries(&f.cores).unwrap().is_empty());
    let absent =
        InstallIntent::Replace(ReplacementConsent::new(&preview.archive_sha256, None, None));
    f.write(&one, &library, &[]);
    reject(
        f.stage(InstallSource::Local, absent.clone(), None),
        REPLACE_REQUIRED,
    );
    let live = f.local().unwrap();
    assert!(apply_pending_v2(&f.cores).is_empty());
    f.write(&two, &library, &[]);
    reject(
        f.stage(InstallSource::Local, absent, None),
        REPLACE_REQUIRED,
    );
    let consent = f.replace(Some(&live.receipt), None);
    let staged = f
        .stage(InstallSource::Local, consent.clone(), None)
        .unwrap();
    assert!(staged.receipt.is_authorized_against(Some(&live.receipt)));
    assert!(!staged.receipt.is_authorized_against(None));
    assert!(!staged.receipt.is_authorized_against(Some(&staged.receipt)));
    assert_eq!(f.local().unwrap().receipt, staged.receipt);
    reject(
        f.stage(InstallSource::Local, consent, None),
        REPLACE_REQUIRED,
    );
    let updated = f.replace(Some(&live.receipt), Some(&staged.receipt));
    assert_eq!(
        f.stage(InstallSource::Local, updated, None)
            .unwrap()
            .receipt,
        staged.receipt
    );
}

#[test]
fn failed_publication_restores_pending_package_and_removal_marker() {
    let f = Fixture::new();
    let library = host_test_library();
    let manifest = manifest(ONE, "1.0.0", &library);
    f.write(&manifest, &library, &[]);
    let old = f.local().unwrap();
    let pending = f.cores.join(PENDING);
    let marker = pending.join(format!("{TWO}{REMOVE_SUFFIX}"));
    fs::write(&marker, []).unwrap();
    let missing_candidate = pending.join("missing");
    assert!(publish_v2(&pending, &missing_candidate, TWO, Some(&old)).is_err());
    assert_eq!(
        read_package_v2(&f.pending(ONE)).unwrap().receipt,
        old.receipt
    );
    assert!(marker.is_file());
    assert!(!f.pending(TWO).exists());
}

#[cfg(unix)]
#[test]
fn pending_symlink_blocks_install_and_removal_mutations() {
    let f = Fixture::new();
    let library = host_test_library();
    f.write(&manifest(ONE, "1.0.0", &library), &library, &[]);
    let external = f._root.path().join("outside");
    fs::create_dir(&external).unwrap();
    fs::create_dir(&f.cores).unwrap();
    std::os::unix::fs::symlink(&external, f.cores.join(PENDING)).unwrap();
    reject(f.local(), COLLISION);
    assert!(mark_removal(&f.cores, ONE).is_err());
    assert!(cancel_pending_install(&f.cores, ONE).is_err());
    assert_eq!(apply_pending_v2(&f.cores).len(), 1);
    assert_eq!(fs::read_dir(external).unwrap().count(), 0);
}
