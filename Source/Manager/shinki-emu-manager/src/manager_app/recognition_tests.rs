use super::*;
use crate::core_package::{CoreFile, CoreManifestV2, InstallIntent, InstallSource};
use shinki_emu_metadata::{AndroidContext, CoreImplementation, RuntimeDescriptor};
use std::io::Write;

pub(super) fn hcb() -> Vec<u8> {
    let mut bytes = vec![0; 16];
    bytes[..4].copy_from_slice(&16u32.to_le_bytes());
    bytes.extend(4u32.to_le_bytes());
    bytes.extend([0, 0, 0, 0, 8, 0, 2, b'T', 0]);
    bytes.extend(1u16.to_le_bytes());
    bytes.extend([0, 5, b'T', b'e', b's', b't', 0]);
    bytes.extend(0u16.to_le_bytes());
    bytes
}

pub(super) fn ps2a() -> Vec<u8> {
    let mut bytes = vec![0; 50];
    bytes[..4].copy_from_slice(b"PS2A");
    for (offset, value) in [(4, 48u32), (20, 2), (40, 2)] {
        bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    bytes
}

pub(super) fn write_game(path: &Path) {
    fs::create_dir_all(path).unwrap();
    fs::write(path.join("boot.hcb"), hcb()).unwrap();
    fs::write(path.join("native-marker"), b"selected runtime fixture").unwrap();
}

/// Header-only payload for shared tests that register their native provider in process.
pub(super) fn manifest(data: &Path, plugin: &str, stem: &str, marker: &[u8]) -> PathBuf {
    let family = match plugin {
        "shinki.emu.musica" => "musica",
        "sena-rs" => "softpal",
        "rfvp" => "fvp",
        _ => panic!("test fixture needs a family for {plugin}"),
    };
    let mut bytes = core_package::tests::host_test_library();
    bytes.extend_from_slice(marker);
    install_fixture(data, plugin, stem, &[(plugin, family)], &bytes)
}

pub(super) fn write_fixture_archive(
    archive: &Path,
    package: &str,
    stem: &str,
    entries: &[(&str, &str)],
    library_bytes: &[u8],
    extra: &[(&str, &[u8])],
) {
    let library = format!("shinki_emu_{stem}.{}", env::consts::DLL_EXTENSION);
    let payload = std::iter::once((library.as_str(), library_bytes)).chain(extra.iter().copied());
    let manifest = CoreManifestV2 {
        schema: shinki_emu_metadata::CORE_PACKAGE_V2_SCHEMA.into(),
        plugin_id: package.into(),
        version: "0.2.0".into(),
        identity: None,
        abi: shinki_emu_manager_core::INDEPENDENT_FAMILY_ABI_FINGERPRINT.into(),
        files: payload
            .clone()
            .map(|(name, bytes)| CoreFile {
                path: name.into(),
                sha256: core_package::sha256_hex(bytes),
            })
            .collect(),
        runtime: RuntimeDescriptor {
            display_name: "Fixture runtime".into(),
            target: env!("SHINKI_EMU_BUILD_TARGET").into(),
            android_context: AndroidContext::Optional,
            implementations: entries
                .iter()
                .map(|&(id, family)| CoreImplementation {
                    plugin_id: id.into(),
                    family_id: family.into(),
                })
                .collect(),
        },
        library: library.clone(),
    };
    let json = serde_json::to_vec(&manifest).unwrap();
    let mut zip = zip::ZipWriter::new(fs::File::create(archive).unwrap());
    for (name, bytes) in payload.chain(std::iter::once(("core.json", json.as_slice()))) {
        zip.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap();
}

pub(super) fn install_fixture(
    data: &Path,
    package: &str,
    stem: &str,
    entries: &[(&str, &str)],
    bytes: &[u8],
) -> PathBuf {
    let archive = tempfile::tempdir().unwrap();
    let path = archive.path().join("core.zip");
    write_fixture_archive(&path, package, stem, entries, bytes, &[]);
    let cores = data.join("cores");
    let staged = core_package::stage_package_v2(
        &path,
        &cores,
        InstallSource::Local,
        InstallIntent::Install,
        None,
    )
    .unwrap();
    assert!(core_package::apply_pending_v2(&cores).is_empty());
    cores
        .join(&staged.receipt.stem)
        .join(&staged.manifest.library)
}

fn legacy_manifest(data: &Path, plugin: &str, stem: &str) -> PathBuf {
    let directory = data.join("cores").join(format!("shinki_emu_{stem}"));
    fs::create_dir_all(&directory).unwrap();
    let library = format!("shinki_emu_{stem}.{}", env::consts::DLL_EXTENSION);
    let bytes = core_package::tests::host_test_library();
    fs::write(directory.join(&library), &bytes).unwrap();
    let manifest = core_package::CoreManifest {
        schema: core_package::CORE_PACKAGE_SCHEMA.into(),
        plugin_id: plugin.into(),
        library: library.clone(),
        version: "0.2.0".into(),
        identity: None,
        recognition: serde_json::from_value(serde_json::json!([{"path":"engine.id"}])).unwrap(),
        abi: shinki_emu_manager_core::INDEPENDENT_FAMILY_ABI_FINGERPRINT.into(),
        files: vec![CoreFile {
            path: library,
            sha256: core_package::sha256_hex(&bytes),
        }],
    };
    let path = directory.join("core.json");
    fs::write(&path, serde_json::to_vec(&manifest).unwrap()).unwrap();
    path
}

pub(super) fn open(data: &Path) -> ShinkiEmuManagerController {
    ShinkiEmuManagerController::open_library(data.into(), FrameMailbox::new(), Vec::new()).unwrap()
}

pub(super) fn settle(app: &mut ShinkiEmuManagerController) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while app.startup_busy() {
        app.poll_platform().unwrap();
        assert!(
            Instant::now() < deadline,
            "owner operation did not complete"
        );
        std::thread::yield_now();
    }
}

pub(super) fn import(app: &mut ShinkiEmuManagerController, path: &Path) -> String {
    if app.host_wake.is_none() {
        app.set_host_wake(std::sync::Arc::new(|| {}));
    }
    app.add_game_directory(path).unwrap();
    settle(app);
    app.library
        .list_games()
        .unwrap()
        .into_iter()
        .find(|game| Path::new(&game.location) == fs::canonicalize(path).unwrap())
        .unwrap()
        .game_id
}

#[test]
fn verified_v2_payload_includes_the_source_marker() {
    const PLUGIN: &str = "shinki.emu.musica";
    const COMMIT: &[u8] = b"0123456789abcdef0123456789abcdef01234567";
    let root = tempfile::tempdir().unwrap();
    let data = root.path().join("manager");
    let archive = root.path().join("core.zip");
    write_fixture_archive(
        &archive,
        PLUGIN,
        "musica",
        &[(PLUGIN, "musica")],
        &core_package::tests::host_test_library(),
        &[("source-commit.txt", COMMIT)],
    );
    let mut app = open(&data);
    app.install_core(&archive).unwrap();
    assert!(
        !app.plugin_available(PLUGIN),
        "the staged package is not live"
    );
    drop(app);

    let app = open(&data);
    let (package, _) = app.registry.installed().resolve(PLUGIN).unwrap();
    let directory = package.library.parent().unwrap();
    assert_eq!(app.emulator_label(PLUGIN), "Fixture runtime · 0.2.0");
    assert!(
        core_package::verify_package_v2(directory, package.standalone.as_ref().unwrap()).is_ok()
    );
    assert_eq!(
        fs::read(directory.join("source-commit.txt"))
            .unwrap()
            .as_slice(),
        COMMIT
    );
    fs::write(
        directory.join("source-commit.txt"),
        b"ffffffffffffffffffffffffffffffffffffffff",
    )
    .unwrap();
    assert_eq!(
        core_package::verify_package_v2(directory, package.standalone.as_ref().unwrap())
            .unwrap_err(),
        "SHINKI_EMU_CORE_PACKAGE_HASH_MISMATCH: source-commit.txt"
    );
}

#[test]
fn legacy_manifests_cannot_expand_recognition_or_offer_a_runtime() {
    use shinki_emu_manager::SnackbarOutcome;
    let root = tempfile::tempdir().unwrap();
    let data = root.path().join("manager");
    let path = root.path().join("title");
    fs::create_dir_all(&path).unwrap();
    fs::write(path.join("engine.id"), b"legacy declaration marker").unwrap();
    let legacy = legacy_manifest(&data, "rfvp", "legacy");
    let unknown = "unknown.third-party";
    legacy_manifest(&data, unknown, "unknown");

    let mut app = open(&data);
    app.set_host_wake(std::sync::Arc::new(|| {}));
    app.add_game_directory(&path).unwrap();
    settle(&mut app);
    assert!(app.library.list_games().unwrap().is_empty());
    assert!(matches!(
        app.snackbar_action().unwrap(),
        SnackbarOutcome::Model(_)
    ));
    let game = app.selected_game().unwrap();
    assert!(app.game_detections(&game.game_id).unwrap().is_empty());
    assert!(!app.plugin_available("rfvp"));
    assert!(app.registry.installed().packages().is_empty());
    assert!(app.model().unwrap().selection.emulator_choices.is_empty());
    assert!(app.diagnose_core(unknown).is_err());
    assert!(app.registry.descriptors().next().is_none());

    // Neither dropping a v1 directory in cores nor explicitly importing its ZIP enables it.
    let archive = data.join("legacy.zip");
    let directory = legacy.parent().unwrap();
    let mut zip = zip::ZipWriter::new(fs::File::create(&archive).unwrap());
    for path in fs::read_dir(directory)
        .unwrap()
        .map(|file| file.unwrap().path())
    {
        zip.start_file(
            path.file_name().unwrap().to_str().unwrap(),
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        zip.write_all(&fs::read(path).unwrap()).unwrap();
    }
    zip.finish().unwrap();
    assert!(app.install_core(&archive).is_err());
}

#[test]
fn installed_package_lifecycle_preserves_host_recognition_and_game_binding() {
    const PACKAGE: &str = "unlisted.container";
    const PLUGIN: &str = "unlisted.fvp";
    let root = tempfile::tempdir().unwrap();
    let data = root.path().join("manager");
    let path = root.path().join("game");
    write_game(&path);
    let archive = root.path().join("core.zip");
    write_fixture_archive(
        &archive,
        PACKAGE,
        "unlisted",
        &[(PLUGIN, "fvp")],
        &core_package::tests::host_test_library(),
        &[],
    );
    let mut app = open(&data);
    let id = import(&mut app, &path);
    app.install_core(&archive).unwrap();
    assert!(!app.candidates.contains_key(&id));
    drop(app);

    let mut app = open(&data);
    assert_eq!(app.candidates[&id].plugin_id, PLUGIN);
    assert!(!app.plugin_available(PACKAGE));
    assert!(app.registry.descriptors().next().is_none());
    app.uninstall_core("shinki_emu_unlisted").unwrap();
    assert!(
        app.candidates.contains_key(&id),
        "pending removal does not affect the live inventory"
    );
    drop(app);

    let mut app = open(&data);
    let game = app.model().unwrap().selection.game;
    assert_eq!(game.engine_id, "fvp");
    assert_eq!(game.emulator_id, PLUGIN);
    assert!(game.missing_core && !game.launchable);
    assert!(!app.candidates.contains_key(&id));
    assert_eq!(app.library.list_games().unwrap().len(), 1);
}

#[test]
fn unrecognized_import_needs_explicit_confirmation_and_registers_only_the_scanned_root() {
    use shinki_emu_manager::SnackbarOutcome;
    use shinki_emu_manager_core::detection::EngineDetection;
    let root = tempfile::tempdir().unwrap();
    let data = root.path().join("manager");
    let chosen = root.path().join("chosen");
    let nested = chosen.join("nested");
    let empty = root.path().join("empty");
    fs::create_dir_all(&nested).unwrap();
    fs::create_dir(&empty).unwrap();
    fs::write(
        nested.join("asset.bin"),
        b"ordinary file without a format signature",
    )
    .unwrap();
    let mut app = open(&data);
    app.set_host_wake(std::sync::Arc::new(|| {}));
    settle(&mut app);
    app.register_library_root(fs::canonicalize(&chosen).unwrap(), false)
        .unwrap();
    settle(&mut app);
    app.refresh_library().unwrap();
    settle(&mut app);
    assert!(app.library.list_games().unwrap().is_empty());
    assert!(
        app.snackbar_action().is_err(),
        "background scans never admit a game"
    );
    let chosen_root = fs::canonicalize(&chosen).unwrap();
    let chosen_root = chosen_root.to_str().unwrap();
    app.remove_library_root(chosen_root).unwrap();
    app.add_game_directory(&chosen).unwrap();
    settle(&mut app);
    assert!(app.library.list_games().unwrap().is_empty());
    assert!(!app.snackbar.view().action.is_empty());
    let moved = root.path().join("moved");
    fs::rename(&chosen, &moved).unwrap();
    assert!(
        app.snackbar_action().is_err(),
        "the request cannot admit a missing root"
    );
    fs::rename(&moved, &chosen).unwrap();
    app.remove_library_root(chosen_root).unwrap();
    app.add_game_directory(&chosen).unwrap();
    settle(&mut app);

    app.add_game_directory(&empty).unwrap();
    settle(&mut app);
    assert!(
        app.snackbar_action().is_err(),
        "a later empty import invalidates the previous offer"
    );
    assert!(app.library.list_games().unwrap().is_empty());

    app.remove_library_root(chosen_root).unwrap();
    settle(&mut app);
    app.add_game_directory(&chosen).unwrap();
    settle(&mut app);
    assert!(matches!(
        app.snackbar_action().unwrap(),
        SnackbarOutcome::Model(_)
    ));
    let games = app.library.list_games().unwrap();
    let [game] = games.as_slice() else {
        panic!("only the chosen root may be added")
    };
    assert_eq!(
        Path::new(&game.location),
        fs::canonicalize(&chosen).unwrap()
    );
    assert_eq!(app.selected_case_id.as_deref(), Some(game.game_id.as_str()));
    assert!(game.family_id.is_none());
    assert!(
        app.library
            .app_state::<Vec<EngineDetection>>(&format!("recognition:{}", game.game_id))
            .unwrap()
            .unwrap()
            .is_empty()
    );
    assert!(app.registry.descriptors().next().is_none());
    assert!(app.snackbar_action().is_err());
    assert_eq!(
        fs::read(nested.join("asset.bin")).unwrap(),
        b"ordinary file without a format signature"
    );
}

#[test]
fn recognized_missing_core_survives_reopen_and_install_without_duplicate_games() {
    let root = tempfile::tempdir().unwrap();
    let game = root.path().join("game");
    write_game(&game);
    let data = root.path().join("manager");
    let mut app = open(&data);
    let id = import(&mut app, &game);
    let saved = app.game(&id).unwrap();
    assert_eq!(saved.family_id.as_deref(), Some("fvp"));
    let model = app.model().unwrap();
    assert!(model.library.games[0].missing_core);
    let selected = model.selection.game;
    assert_eq!(selected.engine_id, "fvp");
    assert!(selected.missing_core);
    assert!(!selected.launchable);
    assert!(selected.problem.contains("核心"));
    assert_eq!(
        app.set_game_emulator(&id, "rfvp").unwrap_err(),
        "SHINKI_EMU_EMULATOR_SELECTION_INVALID"
    );
    assert_eq!(app.launch(&id).unwrap_err(), "SHINKI_EMU_CORE_MISSING");
    drop(app);
    // Installing a package changes availability, not durable game/path identity.
    manifest(&data, "rfvp", "fixture", b"not executed by browsing");
    let mut app = open(&data);
    assert_eq!(app.game(&id).unwrap(), saved);
    import(&mut app, &game);
    assert_eq!(app.library.list_games().unwrap().len(), 1);
    let model = app.model().unwrap();
    assert!(!model.library.games[0].missing_core);
    let selected = model.selection.game;
    assert_eq!(selected.emulator_id, "rfvp");
    assert!(!selected.missing_core);
    assert!(selected.launchable);
    assert!(app.registry.descriptor("rfvp").is_none());
}

#[test]
fn library_groups_games_with_installed_cores_before_other_games_for_every_sort() {
    let root = tempfile::tempdir().unwrap();
    let data = root.path().join("manager");
    manifest(&data, "rfvp", "fixture", b"installed core fixture");
    let mut app = open(&data);
    let mut ids = Vec::new();
    for (title, has_core, start, end) in [
        ("Alpha", false, 1_000, 2_000),
        ("Bravo", true, 3_000, 3_100),
        ("Charlie", false, 6_000, 6_100),
        ("Delta", true, 4_000, 4_600),
    ] {
        let path = root.path().join(title);
        if has_core {
            write_game(&path);
        } else {
            fs::create_dir(&path).unwrap();
            fs::write(path.join("0.txt"), b"*define\ngame\n*start\nend\n").unwrap();
        }
        let id = import(&mut app, &path);
        app.library.set_game_user_title(&id, Some(title)).unwrap();
        let session = app.library.start_play_session(&id, start).unwrap();
        app.library
            .end_play_session(&session, end, PlaySessionEndReason::Leave)
            .unwrap();
        ids.push(id);
    }
    for (mode, order) in [
        ("title", [1, 3, 0, 2]),
        ("recent", [3, 1, 2, 0]),
        ("play_time", [3, 1, 0, 2]),
    ] {
        let games = app.set_library_sort(mode).unwrap().library.games;
        let actual: Vec<_> = games.iter().map(|card| card.id.as_str()).collect();
        assert_eq!(actual, order.map(|index| ids[index].as_str()), "{mode}");
        assert!(games[..2].iter().all(|card| !card.missing_core));
        assert!(games[2..].iter().all(|card| card.missing_core));
    }
}

#[test]
fn rescan_disables_a_binding_when_host_evidence_disappears() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("game");
    write_game(&path);
    let data = root.path().join("manager");
    manifest(
        &data,
        "rfvp",
        "fvp",
        b"installed but not executed by scanning",
    );
    let mut app = open(&data);
    let id = import(&mut app, &path);
    assert!(app.model().unwrap().selection.game.launchable);

    fs::remove_file(path.join("boot.hcb")).unwrap();
    app.refresh_library().unwrap();
    settle(&mut app);
    let model = app.model().unwrap();
    assert!(model.selection.emulator_choices.is_empty());
    assert!(model.selection.game.engine_id.is_empty());
    assert!(model.selection.game.emulator_id.is_empty());
    assert!(!model.selection.game.launchable);
    assert_eq!(
        app.prepare_game_configuration(&id).unwrap_err(),
        "SHINKI_EMU_EMULATOR_SELECTION_REQUIRED"
    );
    assert_eq!(
        app.launch(&id).unwrap_err(),
        "SHINKI_EMU_FAMILY_PROBE_REQUIRED"
    );
    assert!(app.registry.descriptors().next().is_none());
    assert_eq!(
        app.library
            .game_settings(&id)
            .unwrap()
            .unwrap()
            .emulator_id
            .as_deref(),
        Some("rfvp")
    );
}

#[test]
fn ons_detection_shows_missing_core_without_claiming_a_launch_target() {
    let root = tempfile::tempdir().unwrap();
    let game = root.path().join("game");
    fs::create_dir(&game).unwrap();
    fs::write(game.join("0.txt"), b"*define\ngame\n*start\nend\n").unwrap();
    let mut app = open(&root.path().join("manager"));
    let id = import(&mut app, &game);
    assert_eq!(
        app.game(&id).unwrap().family_id.as_deref(),
        Some("onscripter")
    );
    let model = app.model().unwrap();
    assert!(!model.selection.game.launchable);
    assert_eq!(model.selection.game.engine_id, "onscripter");
    assert!(model.selection.game.missing_core);
    assert!(
        model
            .cores
            .engines
            .iter()
            .any(|engine| engine.id == "onscripter")
    );
}

#[test]
fn candidate_layout_needs_explicit_selection_even_with_one_installed_core() {
    let root = tempfile::tempdir().unwrap();
    let game = root.path().join("game");
    fs::create_dir(&game).unwrap();
    fs::write(
        game.join("key.toml"),
        b"schema = \"shinki.emu.musica.keys.v2\"\n",
    )
    .unwrap();
    fs::write(
        game.join("scr.paz"),
        b"script data without a format signature",
    )
    .unwrap();
    fs::write(
        game.join("sys.paz"),
        b"system data without a format signature",
    )
    .unwrap();
    let data = root.path().join("manager");
    let plugin = "shinki.emu.musica";
    manifest(&data, plugin, "musica", b"Musica layout fixture");
    let mut app = open(&data);
    let id = import(&mut app, &game);
    let model = app.model().unwrap();
    assert_eq!(model.selection.game.engine_id, "musica");
    assert_eq!(model.selection.emulator_choices[0].id, plugin);
    assert!(!model.selection.game.launchable);
    assert!(!model.library.games[0].missing_core);
    assert!(model.selection.game.emulator_id.is_empty());
    assert!(app.prepare_game_configuration(&id).is_err());
    assert_eq!(
        app.launch(&id).unwrap_err(),
        "SHINKI_EMU_FAMILY_PROVIDER_SELECTION_REQUIRED"
    );
    drop(app);

    let mut app = open(&data);
    assert!(!app.candidates.contains_key(&id));
    let model = app.set_game_emulator(&id, plugin).unwrap();
    assert_eq!(model.game_settings.configuration_state, "unprepared");
    assert_eq!(app.candidates[&id].plugin_id, plugin);
    assert!(app.registry.descriptors().next().is_none());
}

#[test]
fn multiple_plugins_and_families_need_choice_and_never_replace_saved_binding() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("game");
    fs::create_dir(&path).unwrap();
    fs::write(path.join("resource.bin"), ps2a()).unwrap();
    let data = root.path().join("manager");
    install_fixture(
        &data,
        "unlisted.multi",
        "selectable",
        &[
            ("unlisted.cmvs-a", "cmvs"),
            ("unlisted.cmvs-b", "cmvs"),
            ("unlisted.fvp", "fvp"),
        ],
        &core_package::tests::host_test_library(),
    );
    let mut app = open(&data);
    let id = import(&mut app, &path);
    let model = app.model().unwrap();
    assert_eq!(
        model
            .selection
            .emulator_choices
            .iter()
            .map(|choice| choice.id.as_str())
            .collect::<Vec<_>>(),
        ["unlisted.cmvs-a", "unlisted.cmvs-b"]
    );
    assert!(
        model
            .selection
            .emulator_choices
            .iter()
            .all(|choice| choice.label.contains(&choice.id))
    );
    assert!(!model.selection.game.launchable);
    assert!(!app.candidates.contains_key(&id));
    assert_eq!(app.game(&id).unwrap().family_id.as_deref(), Some("cmvs"));
    assert!(
        app.set_game_emulator(&id, "unlisted.multi").is_err(),
        "a package ID is not a logical implementation"
    );
    assert!(
        app.set_game_emulator(&id, "unlisted.fvp").is_err(),
        "the installed FVP implementation has no evidence yet"
    );
    app.set_game_emulator(&id, "unlisted.cmvs-b").unwrap();
    fs::write(path.join("extra.hcb"), hcb()).unwrap();
    app.refresh_library().unwrap();
    settle(&mut app);
    assert_eq!(app.candidates[&id].plugin_id, "unlisted.cmvs-b");
    assert_eq!(app.probe_choices[&id].len(), 3);
    drop(app);
    let mut app = open(&data);
    assert_eq!(app.candidates[&id].plugin_id, "unlisted.cmvs-b");
    app.set_host_wake(std::sync::Arc::new(|| {}));
    settle(&mut app);
    assert_eq!(app.library.list_games().unwrap().len(), 1);
    assert_eq!(app.candidates[&id].plugin_id, "unlisted.cmvs-b");
    // A new ambiguous directory has no guessed family/plugin binding.
    let second = root.path().join("second");
    fs::create_dir(&second).unwrap();
    fs::write(second.join("resource.bin"), ps2a()).unwrap();
    fs::write(second.join("extra.hcb"), hcb()).unwrap();
    let second_id = import(&mut app, &second);
    assert!(app.game(&second_id).unwrap().family_id.is_none());
    assert!(!app.candidates.contains_key(&second_id));
    let model = app.model().unwrap();
    assert!(model.selection.game.engine_id.is_empty());
    assert_eq!(model.selection.emulator_choices.len(), 3);
    let model = app.set_game_emulator(&second_id, "unlisted.fvp").unwrap();
    assert_eq!(model.selection.game.engine_id, "fvp");
    assert!(model.selection.game.launchable);
}

#[test]
fn missing_saved_plugin_never_rebinds_to_an_installed_alternative() {
    let root = tempfile::tempdir().unwrap();
    let game = root.path().join("game");
    write_game(&game);
    let data = root.path().join("manager");
    manifest(
        &data,
        "rfvp",
        "selectable",
        b"installed core for an explicit choice",
    );
    let mut app = open(&data);
    let id = import(&mut app, &game);
    app.library
        .select_game_emulator(&id, "fvp", "removed.user.plugin")
        .unwrap();
    app.refresh_library().unwrap();
    settle(&mut app);
    assert!(!app.candidates.contains_key(&id));
    let model = app.model().unwrap();
    assert_eq!(model.selection.game.emulator_id, "removed.user.plugin");
    assert_eq!(model.selection.emulator_choices[0].id, "rfvp");
    assert!(!model.selection.game.launchable);
    assert_eq!(app.launch(&id).unwrap_err(), "SHINKI_EMU_CORE_MISSING");
    app.set_game_emulator(&id, "rfvp").unwrap();
    assert_eq!(
        app.library
            .game_settings(&id)
            .unwrap()
            .unwrap()
            .emulator_id
            .as_deref(),
        Some("rfvp")
    );
}

#[test]
fn patch_receipt_configuration_is_deferred_until_explicit_native_validation() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("game");
    write_game(&path);
    let data = root.path().join("manager");
    manifest(&data, "rfvp", "fixture", b"patch output runtime");
    let mut app = open(&data);
    let id = import(&mut app, &path);
    let profile = shinki_emu_patch::OutputProfile {
        plugin_id: "rfvp".into(),
        configuration: BTreeMap::from([("launch_mode".into(), "title".into())]),
        required_capabilities: shinki_emu_abi::CAP_NATIVE_SCRIPT_IDENTITY,
    };
    let choices = app.probe_choices[&id].clone();
    let selected = app.select_import_profile(&choices, &profile).unwrap();
    app.apply_import_profile(&id, choices, selected, &profile)
        .unwrap();
    assert!(app.registry.descriptors().next().is_none());
    assert_eq!(
        app.library
            .app_state::<BTreeMap<String, String>>(&format!("pending-patch-configuration:{id}"))
            .unwrap(),
        Some(profile.configuration)
    );
    assert_eq!(
        app.library
            .game_settings(&id)
            .unwrap()
            .unwrap()
            .emulator_id
            .as_deref(),
        Some("rfvp")
    );
    let settings = app.model().unwrap().game_settings;
    assert_eq!(settings.configuration_state, "unprepared");
    assert!(settings.fields.is_empty());
}

#[cfg(windows)]
mod native_consumer {
    use super::*;
    use shinki_emu_manager_core::model::{ConfigEntry, ConfigValue};
    use std::{ffi::c_void, os::windows::ffi::OsStrExt};
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryW(path: *const u16) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
        fn FreeLibrary(module: *mut c_void) -> i32;
    }
    struct Counters {
        module: *mut c_void,
        count: unsafe extern "C" fn(u32) -> u64,
    }
    impl Counters {
        fn open(path: &Path) -> Self {
            let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
            unsafe {
                let module = LoadLibraryW(wide.as_ptr());
                assert!(
                    !module.is_null(),
                    "fixture library unavailable: {}",
                    path.display()
                );
                let symbol = GetProcAddress(module, c"recognition_fixture_count".as_ptr().cast());
                assert!(!symbol.is_null());
                Self {
                    module,
                    count: std::mem::transmute::<*mut c_void, unsafe extern "C" fn(u32) -> u64>(
                        symbol,
                    ),
                }
            }
        }
        fn values(&self) -> [u64; 6] {
            std::array::from_fn(|index| unsafe { (self.count)(index as u32) })
        }
    }
    impl Drop for Counters {
        fn drop(&mut self) {
            unsafe {
                FreeLibrary(self.module);
            }
        }
    }
    fn install(data: &Path, variable: &str, plugin: &str, stem: &str) -> PathBuf {
        let source = env::var_os(variable).expect("run the native-fixture gate first");
        let family = match plugin {
            "rfvp" => "fvp",
            "siglus_rs" => "siglus",
            "ethornell-rs" => "ethornell",
            _ => panic!("test fixture needs a family for {plugin}"),
        };
        install_fixture(
            data,
            plugin,
            stem,
            &[(plugin, family)],
            &fs::read(source).unwrap(),
        )
    }
    #[test]
    fn scan_library_and_core_list_execute_no_available_or_failing_native_entry() {
        let root = tempfile::tempdir().unwrap();
        let data = root.path().join("manager");
        let selected = install(&data, "SHINKI_TEST_NATIVE_FIXTURE", "rfvp", "selected");
        let other = install(
            &data,
            "SHINKI_TEST_NATIVE_ALTERNATIVE",
            "siglus_rs",
            "other",
        );
        let failure = install(
            &data,
            "SHINKI_TEST_NATIVE_FAILURE",
            "ethornell-rs",
            "failure",
        );
        let game = root.path().join("game");
        write_game(&game);
        let mut app = open(&data);
        let initial = app.model().unwrap();
        assert!(
            initial
                .cores
                .items
                .iter()
                .all(|core| core.capabilities.is_empty())
        );
        let id = import(&mut app, &game);
        app.select_case(&id).unwrap();
        app.search("").unwrap();
        app.model().unwrap();
        assert_eq!(app.registry.descriptors().count(), 0);
        let selected_calls = Counters::open(&selected);
        let other_calls = Counters::open(&other);
        let failure_calls = Counters::open(&failure);
        assert_eq!(selected_calls.values(), [0; 6]);
        assert_eq!(other_calls.values(), [0; 6]);
        assert_eq!(failure_calls.values(), [0; 6]);
        println!(
            "consumer scan/library/core-list native calls: selected={:?} other={:?} failing={:?}",
            selected_calls.values(),
            other_calls.values(),
            failure_calls.values()
        );
        let pending = app.prepare_game_configuration(&id).unwrap();
        assert_eq!(pending.game_settings.configuration_state, "loading");
        settle(&mut app);
        assert_eq!(
            app.model().unwrap().game_settings.configuration_state,
            "ready"
        );
        assert!(!app.model().unwrap().game_settings.fields.is_empty());
        let called = selected_calls.values();
        assert_eq!(&called[..4], &[1, 1, 1, 0]);
        assert_eq!(other_calls.values(), [0; 6]);
        assert_eq!(failure_calls.values(), [0; 6]);
        app.diagnose_core("ethornell-rs").unwrap();
        settle(&mut app);
        assert_eq!(app.configuration_state(Some("ethornell-rs")), "failed");
        assert_eq!(selected_calls.values(), called);
        assert_eq!(other_calls.values(), [0; 6]);
        let failed = failure_calls.values();
        assert_eq!(&failed[..4], &[1, 1, 0, 0]);
        app.model().unwrap();
        assert_eq!(failure_calls.values(), failed);
        // Starting validates/opens only the selected implementation.
        app.set_host_wake(std::sync::Arc::new(|| {}));
        app.window_state = Some(WindowState {
            width: 1,
            height: 1,
            scale_factor: 1.0,
            focused: true,
            visible: true,
            suspended: false,
        });
        app.launch(&id).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while !app.active.as_ref().is_some_and(|active| active.opened) {
            app.poll_platform().unwrap();
            assert!(
                Instant::now() < deadline,
                "selected native open did not complete: {}",
                app.diagnostic
            );
            std::thread::yield_now();
        }
        assert_eq!(selected_calls.values()[4], 1);
        assert!(selected_calls.values()[3] >= 2);
        assert_eq!(other_calls.values(), [0; 6]);
        assert_eq!(failure_calls.values(), failed);
        app.leave_game().unwrap();
    }

    #[test]
    #[ignore = "requires a native DLL built with --cfg fixture_unlisted in SHINKI_TEST_NATIVE_UNLISTED"]
    fn unlisted_logical_core_installs_and_launches_only_after_host_recognition() {
        const PACKAGE: &str = "demo.runtime";
        const PLUGIN: &str = "demo.fvp";
        let root = tempfile::tempdir().unwrap();
        let data = root.path().join("manager");
        let archive = root.path().join("unlisted.zip");
        let source = env::var_os("SHINKI_TEST_NATIVE_UNLISTED").unwrap();
        write_fixture_archive(
            &archive,
            PACKAGE,
            "unlisted",
            &[("demo.future", "unknown-engine"), (PLUGIN, "fvp")],
            &fs::read(source).unwrap(),
            &[],
        );
        let mut app = open(&data);
        app.install_core(&archive).unwrap();
        assert!(!app.plugin_available(PLUGIN));
        drop(app);

        let valid_game = root.path().join("game");
        write_game(&valid_game);
        let unknown_game = root.path().join("unknown");
        fs::create_dir(&unknown_game).unwrap();
        fs::write(
            unknown_game.join("native-marker"),
            b"native-only evidence is insufficient",
        )
        .unwrap();
        let mut app = open(&data);
        let (core, _) = app.registry.installed().resolve(PLUGIN).unwrap();
        let calls = Counters::open(&core.library);
        assert!(!app.plugin_available(PACKAGE));
        assert!(!app.plugin_available("demo.future"));
        app.set_host_wake(std::sync::Arc::new(|| {}));
        app.add_game_directory(&unknown_game).unwrap();
        settle(&mut app);
        app.snackbar_action().unwrap();
        let unknown_id = app.selected_game().unwrap().game_id;
        app.library
            .select_game_emulator(&unknown_id, "fvp", PLUGIN)
            .unwrap();
        app.library
            .set_app_state(&format!("manual-core:{unknown_id}"), PLUGIN)
            .unwrap();
        app.restore_recognition().unwrap();
        assert!(app.prepare_game_configuration(&unknown_id).is_err());
        assert!(app.launch(&unknown_id).is_err());
        let id = import(&mut app, &valid_game);
        let model = app.model().unwrap();
        assert_eq!(model.selection.game.emulator_id, PLUGIN);
        assert!(model.selection.game.launchable);
        assert_eq!(calls.values(), [0; 6]);

        app.window_state = Some(WindowState {
            width: 1,
            height: 1,
            scale_factor: 1.0,
            focused: true,
            visible: true,
            suspended: false,
        });
        app.launch(&id).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while app.mailbox.identity().unwrap().is_none() {
            app.poll_platform().unwrap();
            assert!(
                Instant::now() < deadline,
                "unlisted core did not publish a frame: {}",
                app.diagnostic
            );
            std::thread::yield_now();
        }
        let counts = calls.values();
        assert_eq!(&counts[..3], &[1, 1, 1]);
        assert!(counts[3] >= 1);
        assert_eq!(counts[4], 1);
        app.leave_game().unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while app.active.is_some() {
            app.poll_platform().unwrap();
            assert!(
                Instant::now() < deadline,
                "unlisted core session did not close"
            );
            std::thread::yield_now();
        }

        let rejected_game = root.path().join("recognized-but-rejected");
        fs::create_dir(&rejected_game).unwrap();
        fs::write(rejected_game.join("boot.hcb"), hcb()).unwrap();
        let rejected_id = import(&mut app, &rejected_game);
        assert_eq!(app.candidates[&rejected_id].plugin_id, PLUGIN);
        app.launch(&rejected_id).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        let error = loop {
            if let Err(error) = app.poll_platform() {
                break error;
            }
            assert!(
                Instant::now() < deadline,
                "unlisted core probe did not reject the game"
            );
            std::thread::yield_now();
        };
        assert!(
            error.contains("SHINKI_EMU_FAMILY_FRESH_PROBE_NO_MATCH"),
            "{error}"
        );
        assert_eq!(
            calls.values()[4],
            1,
            "failed native validation must not open another session"
        );
        assert_eq!(
            app.selected_emulator(&rejected_id).unwrap().as_deref(),
            Some(PLUGIN)
        );
    }

    #[test]
    #[ignore = "read-only local game directories and compiled native fixtures supplied by the consumer smoke gate"]
    fn real_directory_consumer_smoke() {
        let root = tempfile::tempdir().unwrap();
        let data = root.path().join("manager");
        let selected = install(&data, "SHINKI_TEST_NATIVE_FIXTURE", "rfvp", "selected");
        let other = install(
            &data,
            "SHINKI_TEST_NATIVE_ALTERNATIVE",
            "siglus_rs",
            "other",
        );
        let failure = install(
            &data,
            "SHINKI_TEST_NATIVE_FAILURE",
            "ethornell-rs",
            "failure",
        );
        let paths: Vec<PathBuf> = serde_json::from_str(
            &env::var("SHINKI_RECOGNITION_SMOKE_PATHS").expect("explicit smoke paths"),
        )
        .unwrap();
        assert!(!paths.is_empty());
        let mut app = open(&data);
        for path in &paths {
            let id = import(&mut app, path);
            app.select_case(&id).unwrap();
            let detections = app
                .library
                .app_state::<Vec<shinki_emu_manager_core::detection::EngineDetection>>(&format!(
                    "recognition:{id}"
                ))
                .unwrap()
                .unwrap();
            assert!(!detections.is_empty());
            println!("consumer {} => {:?}", path.display(), detections);
        }
        let model = app.model().unwrap();
        assert_eq!(model.library.games.len(), paths.len());
        assert!(
            model
                .cores
                .items
                .iter()
                .all(|item| item.capabilities.is_empty())
        );
        assert_eq!(app.registry.descriptors().count(), 0);
        for library in [selected, other, failure] {
            let counters = Counters::open(&library);
            assert_eq!(counters.values(), [0; 6]);
            println!(
                "consumer scan/library/core-list {} => native calls {:?}",
                library.display(),
                counters.values()
            );
        }
    }

    #[test]
    fn imported_enum_requires_game_preparation_even_when_core_is_loaded_and_after_reopen() {
        for reopen in [false, true] {
            let root = tempfile::tempdir().unwrap();
            let data = root.path().join("manager");
            let library = install(&data, "SHINKI_TEST_NATIVE_FIXTURE", "rfvp", "selected");
            let game = root.path().join("converted");
            write_game(&game);
            fs::write(
                game.join("shinki-patch-result.json"),
                serde_json::to_vec(&serde_json::json!({
                    "schema": "shinki.emu.file_patch.v1",
                    "profile": { "plugin_id": "rfvp", "configuration": { "launch_mode": "title" } }
                }))
                .unwrap(),
            )
            .unwrap();
            let mut app = open(&data);
            app.diagnose_core("rfvp").unwrap();
            settle(&mut app);
            let calls = Counters::open(&library);
            let activated = calls.values();
            let id = import(&mut app, &game);
            let key = format!("pending-patch-configuration:{id}");
            assert_eq!(calls.values(), activated, "import must remain data-only");
            if reopen {
                drop(app);
                app = open(&data);
            }
            let model = app.select_case(&id).unwrap();
            assert_eq!(model.game_settings.configuration_state, "unprepared");
            assert!(model.game_settings.fields.is_empty());
            assert!(
                app.library
                    .app_state::<BTreeMap<String, String>>(&key)
                    .unwrap()
                    .is_some()
            );
            app.prepare_game_configuration(&id).unwrap();
            settle(&mut app);
            assert_eq!(
                app.model().unwrap().game_settings.configuration_state,
                "ready"
            );
            assert!(
                app.library
                    .app_state::<BTreeMap<String, String>>(&key)
                    .unwrap()
                    .is_none()
            );
            assert_eq!(
                app.library.family_overrides("rfvp", &id).unwrap(),
                [ConfigEntry {
                    id: "launch_mode".into(),
                    value: ConfigValue::Enum("title".into())
                }]
            );
            app.set_game_config(&id, "launch_mode", "direct").unwrap();
            app.prepare_game_configuration(&id).unwrap();
            settle(&mut app);
            assert_eq!(
                app.library.family_overrides("rfvp", &id).unwrap()[0].value,
                ConfigValue::Enum("direct".into())
            );
        }
    }

    #[test]
    fn scoped_configuration_error_follows_game_plugin_and_survives_unrelated_notices() {
        let root = tempfile::tempdir().unwrap();
        let data = root.path().join("manager");
        let selected = install(&data, "SHINKI_TEST_NATIVE_FIXTURE", "rfvp", "selected");
        let failure = install(
            &data,
            "SHINKI_TEST_NATIVE_FAILURE",
            "ethornell-rs",
            "failure",
        );
        install_fixture(
            &data,
            "cmvs-rs",
            "alternate_cmvs",
            &[("cmvs-rs", "cmvs")],
            &core_package::tests::host_test_library(),
        );
        let first = root.path().join("first");
        let second = root.path().join("second");
        write_game(&first);
        write_game(&second);
        fs::write(first.join("other-family.bin"), ps2a()).unwrap();
        let receipt = first.join("shinki-patch-result.json");
        fs::write(&receipt, serde_json::to_vec(&serde_json::json!({
            "schema": "shinki.emu.file_patch.v1",
            "profile": { "plugin_id": "rfvp", "configuration": { "unsupported_field": "value" } }
        })).unwrap()).unwrap();
        let mut app = open(&data);
        let first_id = import(&mut app, &first);
        let second_id = import(&mut app, &second);
        app.select_case(&first_id).unwrap();
        let selected_calls = Counters::open(&selected);
        let failure_calls = Counters::open(&failure);
        assert_eq!(selected_calls.values(), [0; 6]);
        assert_eq!(failure_calls.values(), [0; 6]);
        let loading = app.prepare_game_configuration(&first_id).unwrap();
        assert_eq!(loading.game_settings.configuration_state, "loading");
        assert!(loading.game_settings.configuration_error.is_empty());
        assert!(
            app.select_case(&second_id)
                .unwrap()
                .game_settings
                .configuration_error
                .is_empty()
        );
        settle(&mut app);
        assert!(
            app.model()
                .unwrap()
                .game_settings
                .configuration_error
                .is_empty(),
            "late failure belongs to the requested game, not the currently viewed game"
        );
        let error = app
            .select_case(&first_id)
            .unwrap()
            .game_settings
            .configuration_error;
        assert!(error.contains("unknown field"));
        assert!(
            app.game_configuration_error(&first_id, Some("cmvs-rs"))
                .is_empty(),
            "the cached error must also match the requested plugin"
        );
        let calls = selected_calls.values();
        assert_eq!(&calls[..4], &[1, 1, 1, 0]);
        app.plugin_errors.insert(
            "unrelated".into(),
            "SHINKI_EMU_CORE_PACKAGE_MANIFEST: unrelated notice".into(),
        );
        let unrelated = app.model().unwrap();
        assert_eq!(unrelated.notices.items[0].core, "unrelated");
        assert_eq!(unrelated.game_settings.configuration_error, error);
        app.diagnostic.clear();
        assert_eq!(
            app.model().unwrap().game_settings.configuration_error,
            error
        );
        assert!(
            app.select_case(&second_id)
                .unwrap()
                .game_settings
                .configuration_error
                .is_empty()
        );
        assert_eq!(
            app.select_case(&first_id)
                .unwrap()
                .game_settings
                .configuration_error,
            error
        );
        assert_eq!(
            app.set_game_emulator(&first_id, "rfvp")
                .unwrap()
                .game_settings
                .configuration_error,
            error
        );
        let changed = app.set_game_emulator(&first_id, "cmvs-rs").unwrap();
        assert!(changed.game_settings.configuration_error.is_empty());
        assert_eq!(changed.game_settings.configuration_state, "unprepared");
        app.set_game_emulator(&first_id, "rfvp").unwrap();
        assert!(
            app.model()
                .unwrap()
                .game_settings
                .configuration_error
                .is_empty()
        );
        assert_eq!(selected_calls.values(), calls);
        assert_eq!(failure_calls.values(), [0; 6]);
        app.prepare_game_configuration(&first_id).unwrap();
        settle(&mut app);
        assert_eq!(
            app.model().unwrap().game_settings.configuration_error,
            error
        );
        fs::write(
            &receipt,
            serde_json::to_vec(&serde_json::json!({
                "schema": "shinki.emu.file_patch.v1",
                "profile": { "plugin_id": "rfvp", "configuration": { "launch_mode": "title" } }
            }))
            .unwrap(),
        )
        .unwrap();
        let first_root = fs::canonicalize(&first).unwrap();
        app.remove_library_root(first_root.to_str().unwrap())
            .unwrap();
        settle(&mut app);
        import(&mut app, &first);
        let retry = app.prepare_game_configuration(&first_id).unwrap();
        assert_eq!(retry.game_settings.configuration_state, "loading");
        assert!(retry.game_settings.configuration_error.is_empty());
        settle(&mut app);
        let success = app.model().unwrap();
        assert_eq!(success.game_settings.configuration_state, "ready");
        assert!(success.game_settings.configuration_error.is_empty());
        assert_eq!(selected_calls.values(), calls);
        assert_eq!(failure_calls.values(), [0; 6]);
        println!(
            "scoped game error: unrelated/dismiss/game-switch/same-plugin retained; plugin-switch/retry/success cleared; native={calls:?}, unrelated={:?}",
            failure_calls.values()
        );
    }

    #[test]
    fn scoped_configuration_error_for_defaults_uses_only_current_plugin() {
        let root = tempfile::tempdir().unwrap();
        let data = root.path().join("manager");
        let selected = install(&data, "SHINKI_TEST_NATIVE_FIXTURE", "rfvp", "selected");
        let failure = install(
            &data,
            "SHINKI_TEST_NATIVE_FAILURE",
            "ethornell-rs",
            "failure",
        );
        let mut app = open(&data);
        app.set_host_wake(std::sync::Arc::new(|| {}));
        settle(&mut app);
        let selected_calls = Counters::open(&selected);
        let failure_calls = Counters::open(&failure);
        let loading = app.select_emulator_defaults("ethornell-rs").unwrap();
        assert_eq!(loading.cores.default_configuration_state, "loading");
        assert!(loading.cores.default_configuration_error.is_empty());
        settle(&mut app);
        let failed = app.model().unwrap();
        let error = failed.cores.default_configuration_error;
        assert_eq!(failed.cores.default_plugin, "ethornell-rs");
        assert_eq!(failed.cores.default_configuration_state, "failed");
        assert!(!error.is_empty());
        let calls = failure_calls.values();
        assert_eq!(&calls[..4], &[1, 1, 0, 0]);
        app.plugin_errors.insert(
            "unrelated".into(),
            "SHINKI_EMU_CORE_PACKAGE_MANIFEST: unrelated notice".into(),
        );
        app.diagnostic.clear();
        assert_eq!(
            app.model().unwrap().cores.default_configuration_error,
            error
        );
        assert_eq!(selected_calls.values(), [0; 6]);
        assert_eq!(failure_calls.values(), calls);
        let cleared = app.select_emulator_defaults("").unwrap();
        assert!(cleared.cores.default_plugin.is_empty());
        assert!(cleared.cores.default_configuration_error.is_empty());
        app.select_emulator_defaults("rfvp").unwrap();
        app.select_emulator_defaults("").unwrap();
        settle(&mut app);
        let cancelled_selection = app.model().unwrap();
        assert!(
            cancelled_selection.cores.default_plugin.is_empty(),
            "late success must not restore a cleared selection"
        );
        assert!(
            cancelled_selection
                .cores
                .default_configuration_error
                .is_empty()
        );
        let selected_once = selected_calls.values();
        assert_eq!(&selected_once[..4], &[1, 1, 1, 0]);
        app.select_emulator_defaults("rfvp").unwrap();
        settle(&mut app);
        let success = app.model().unwrap();
        assert_eq!(success.cores.default_plugin, "rfvp");
        assert_eq!(success.cores.default_configuration_state, "ready");
        assert!(success.cores.default_configuration_error.is_empty());
        assert_eq!(selected_calls.values(), selected_once);
        let retry = app.select_emulator_defaults("ethornell-rs").unwrap();
        assert_eq!(retry.cores.default_configuration_state, "loading");
        assert!(retry.cores.default_configuration_error.is_empty());
        settle(&mut app);
        assert!(
            !app.model()
                .unwrap()
                .cores
                .default_configuration_error
                .is_empty()
        );
        assert_eq!(&failure_calls.values()[..4], &[2, 2, 0, 0]);
        assert_eq!(selected_calls.values(), selected_once);
        println!(
            "scoped defaults error: notice-dismiss preserved; clear/pending-selection/success/retry associated correctly; selected={selected_once:?}, explicit failing retries={:?}",
            failure_calls.values()
        );
    }
}

#[cfg(windows)]
#[test]
fn manager_requires_an_installed_cmvs_package_for_activation() {
    let root = tempfile::tempdir().unwrap();
    let game = root.path().join("game");
    fs::create_dir(&game).unwrap();
    fs::write(game.join("resource.bin"), ps2a()).unwrap();
    let mut app = open(&root.path().join("manager"));
    let id = import(&mut app, &game);
    assert_eq!(
        app.set_game_emulator(&id, "shinki.emu.cmvs").unwrap_err(),
        "SHINKI_EMU_EMULATOR_SELECTION_INVALID"
    );
    assert!(!app.model().unwrap().selection.game.launchable);
    assert_eq!(app.launch(&id).unwrap_err(), "SHINKI_EMU_CORE_MISSING");
    assert!(app.registry.descriptors().next().is_none());
}

#[cfg(windows)]
#[test]
fn scan_skips_a_locked_game_and_keeps_existing_library_data() {
    use std::os::windows::fs::OpenOptionsExt;
    let root = tempfile::tempdir().unwrap();
    let library = root.path().join("games");
    let path = library.join("title");
    let sibling = library.join("readable");
    write_game(&path);
    let mut app = open(&root.path().join("manager"));
    let id = import(&mut app, &path);
    let saved = app.game(&id).unwrap();
    write_game(&sibling);
    let locked = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(path.join("boot.hcb"))
        .unwrap();
    app.add_game_directory(&library).unwrap();
    settle(&mut app);
    assert!(matches!(app.startup_state, background::StartupState::Ready));
    assert!(app.diagnostic.is_empty());
    assert_eq!(app.library.list_games().unwrap().len(), 2);
    assert_eq!(app.game(&id).unwrap(), saved);
    assert!(app.registry.is_ready());
    drop(locked);
    app.refresh_library().unwrap();
    settle(&mut app);
    assert!(matches!(app.startup_state, background::StartupState::Ready));
    assert_eq!(app.game(&id).unwrap(), saved);
    assert_eq!(app.library.list_games().unwrap().len(), 2);
    assert_eq!(app.registry.descriptors().count(), 0);
}

#[cfg(windows)]
#[test]
fn scan_skips_an_unreadable_patch_receipt_and_imports_other_games() {
    use std::os::windows::fs::OpenOptionsExt;
    let root = tempfile::tempdir().unwrap();
    let library = root.path().join("games");
    let locked_game = library.join("locked");
    let readable = library.join("readable");
    write_game(&locked_game);
    write_game(&readable);
    let receipt = locked_game.join("shinki-patch-result.json");
    fs::write(&receipt, b"{}").unwrap();
    let _locked = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(receipt)
        .unwrap();
    let mut app = open(&root.path().join("manager"));
    app.set_host_wake(std::sync::Arc::new(|| {}));
    settle(&mut app);
    app.add_game_directory(&library).unwrap();
    settle(&mut app);
    assert!(
        matches!(app.startup_state, background::StartupState::Ready),
        "{}",
        app.startup_status()
    );
    assert!(app.diagnostic.is_empty());
    let games = app.library.list_games().unwrap();
    assert_eq!(games.len(), 1);
    assert_eq!(
        fs::canonicalize(&games[0].location).unwrap(),
        fs::canonicalize(readable).unwrap()
    );
}
