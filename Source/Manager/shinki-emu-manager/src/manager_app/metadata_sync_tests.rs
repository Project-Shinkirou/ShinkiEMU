use super::super::{probe_state_tests::settle_background, recognition_tests::write_game};
use super::*;
use crate::metadata_cache::tests::{compatibility_json, files, index, patch_catalog_json};
use shinki_emu_manager_core::ExternalIdentityRecord;
use shinki_emu_manager_ui_slint::tr;

const MUSICA: &str = "shinki.emu.musica";
const SENA: &str = "sena-rs";

fn runtime_files(compatibility: Vec<u8>, presets: &str) -> Vec<(String, Vec<u8>)> {
    let mut tree = files(compatibility, presets);
    tree.iter_mut()
        .find(|(path, _)| path == "cores.json")
        .unwrap()
        .1 = br#"{"schema":"shinki.emu.core_repository.v2","entries":[]}"#.to_vec();
    tree
}

fn controller(root: &Path) -> ShinkiEmuManagerController {
    ShinkiEmuManagerController::open_library(root.into(), FrameMailbox::new(), Vec::new()).unwrap()
}

fn pin(release_id: &str) -> GameRelease {
    GameRelease {
        release_id: release_id.into(),
        title: String::new(),
    }
}

fn entry(release_id: &str, emulator: &str, status: &str) -> String {
    let (platform, architecture, variant) = host_compatibility_target();
    format!(
        r#"{{"vn_id":"v17","release_id":"{release_id}","emulator":"{emulator}","status":"{status}","notes":"note","platform":"{platform}","architecture":"{architecture}","variant":"{variant}","updated_at_unix_ms":1}}"#
    )
}

fn catalog_with(root: &Path, entries: &[String], presets: &str) -> MetadataCatalog {
    let directory = root.join("catalog");
    let tree = files(compatibility_json(&entries.join(",")), presets);
    crate::metadata_cache::tests::write_tree(&directory, 1, &tree);
    MetadataCatalog::load(&directory, MetadataSource::Bundled).unwrap()
}

fn candidate(plugin_id: &str) -> Candidate {
    Candidate {
        plugin_id: plugin_id.into(),
        family_id: "family".into(),
    }
}

fn linked_game(app: &mut ShinkiEmuManagerController, game_id: &str, emulator: Option<&str>) {
    app.library
        .add_game(&GameRecord {
            game_id: game_id.into(),
            title: "Game".into(),
            user_title: None,
            location: format!("fixtures/{game_id}"),
            family_id: Some("family".into()),
            content_fingerprint: None,
            added_at_unix_ms: 1,
        })
        .unwrap();
    app.library
        .set_external_identity(&ExternalIdentityRecord {
            game_id: game_id.into(),
            provider: "vndb".into(),
            remote_id: "v17".into(),
            provenance: "test".into(),
            linked_at_unix_ms: 1,
        })
        .unwrap();
    if let Some(emulator) = emulator {
        app.candidates.insert(game_id.into(), candidate(emulator));
    }
}

fn identities(app: &ShinkiEmuManagerController, game_id: &str) -> Vec<ExternalIdentityRecord> {
    app.library.external_identities(game_id).unwrap()
}

#[test]
fn pinned_release_and_current_emulator_select_the_compatibility_record() {
    let root = tempfile::tempdir().unwrap();
    let mut app = controller(root.path());
    app.metadata_catalog = Some(catalog_with(
        root.path(),
        &[entry("r1", MUSICA, "perfect"), entry("r1", SENA, "flawed")],
        "",
    ));
    linked_game(&mut app, "game", Some(SENA));
    app.pinned_releases.insert("game".into(), pin("r1"));
    let linked = identities(&app, "game");
    assert_eq!(app.compatibility_status("game", &linked), "flawed");
    let view = app.compat_view("game", &linked, 2);
    assert_eq!(view.status, "flawed");
    assert_eq!(view.release_id, "r1");
    assert!(view.hint.is_empty());
}

#[test]
fn single_release_is_used_without_a_pin() {
    let root = tempfile::tempdir().unwrap();
    let mut app = controller(root.path());
    app.metadata_catalog = Some(catalog_with(
        root.path(),
        &[entry("r1", MUSICA, "perfect"), entry("r1", SENA, "flawed")],
        "",
    ));
    linked_game(&mut app, "game", Some(MUSICA));
    let linked = identities(&app, "game");
    assert_eq!(app.compatibility_status("game", &linked), "perfect");
}

#[test]
fn several_releases_without_a_pin_are_undecided() {
    let root = tempfile::tempdir().unwrap();
    let mut app = controller(root.path());
    app.metadata_catalog = Some(catalog_with(
        root.path(),
        &[
            entry("r1", MUSICA, "perfect"),
            entry("r2", MUSICA, "flawed"),
        ],
        "",
    ));
    linked_game(&mut app, "game", Some(MUSICA));
    let linked = identities(&app, "game");
    assert_eq!(app.compatibility_status("game", &linked), "");
    let view = app.compat_view("game", &linked, 2);
    assert_eq!(view.hint, tr!("选择发行版本以查看兼容性"));
    assert!(view.status.is_empty());

    app.candidates.remove("game");
    app.pinned_releases.insert("game".into(), pin("r1"));
    assert_eq!(
        app.compatibility_match("game", &linked),
        CompatibilityMatch::NoEmulator {
            release_id: "r1".into()
        }
    );
}

#[test]
fn report_url_carries_release_emulator_and_versions() {
    let root = tempfile::tempdir().unwrap();
    super::recognition_tests::manifest(root.path(), SENA, "sena", b"manifest-only version fixture");
    let mut app = controller(root.path());
    app.metadata_catalog = Some(catalog_with(
        root.path(),
        &[entry("r1", SENA, "flawed")],
        "",
    ));
    linked_game(&mut app, "game", Some(SENA));
    let url = app.report_url("game", &identities(&app, "game"));
    let (platform, architecture, variant) = host_compatibility_target();
    assert_eq!(
        url,
        format!(
            "https://github.com/Project-Shinkirou/shinki-metadata/issues/new?template=compatibility.yml&vid=v17&rid=r1&emulator=sena-rs&platform={platform}&architecture={architecture}&variant={variant}&emulator_version=0.2.0&manager_version={}",
            shinki_emu_manager::version()
        )
    );
    app.library
        .add_game(&GameRecord {
            game_id: "unlinked".into(),
            title: "Unlinked".into(),
            user_title: None,
            location: "fixtures/unlinked".into(),
            family_id: None,
            content_fingerprint: None,
            added_at_unix_ms: 1,
        })
        .unwrap();
    let view = app.compat_view("unlinked", &[], 2);
    assert!(view.report_url.is_empty());
    assert_eq!(view.hint, tr!("先关联 VNDB 作品"));
}

#[test]
fn recommended_patch_is_marked_in_the_recipe_list() {
    let root = tempfile::tempdir().unwrap();
    let mut app = controller(root.path());
    let preset = format!(
        r#"{{"vn_id":"v17","release_id":"r1","emulator":"{MUSICA}","summary":"推荐","configuration":{{}},"patch":"musica-eden-cn"}}"#
    );
    app.metadata_catalog = Some(catalog_with(root.path(), &[], &preset));
    linked_game(&mut app, "game", Some(MUSICA));
    let recipes = app.patch_recipes("game", "v17").unwrap();
    assert_eq!(recipes.len(), 1);
    assert!(recipes[0].recommended);
}

#[test]
fn patch_recipes_match_the_vndb_work_and_an_emulator_of_the_game() {
    let root = tempfile::tempdir().unwrap();
    let mut app = controller(root.path());
    let directory = root.path().join("catalog");
    let mut tree = files(compatibility_json(""), "");
    tree.retain(|(path, _)| !path.starts_with("patches/") && path != "patches-v2.json");
    tree.push((
        "patches/catalog.json".into(),
        format!(
            r#"[{{"id":"musica","title":"Musica","script":"a.luau","vn_ids":["v17","v18"],"emulators":["{MUSICA}"]}},
            {{"id":"sena","title":"Sena","script":"a.luau","vn_ids":["v17"],"emulators":["{SENA}"]}},
            {{"id":"other","title":"Other","script":"a.luau","vn_ids":["v99"],"emulators":["{MUSICA}","{SENA}"]}}]"#
        )
        .into_bytes(),
    ));
    let catalog = patch_catalog_json(&tree.last().unwrap().1);
    tree.push(("patches-v2.json".into(), catalog));
    tree.push(("patches/a.luau".into(), b"return {}".to_vec()));
    crate::metadata_cache::tests::write_tree(&directory, 1, &tree);
    app.metadata_catalog =
        Some(MetadataCatalog::load(&directory, MetadataSource::Bundled).unwrap());
    linked_game(&mut app, "game", Some(MUSICA));
    let ids = |app: &ShinkiEmuManagerController| {
        app.patch_recipes("game", "v17")
            .unwrap()
            .into_iter()
            .map(|recipe| recipe.id)
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(&app), ["musica"]);
    app.candidates.remove("game");
    app.probe_choices
        .insert("game".into(), vec![candidate(MUSICA), candidate(SENA)]);
    assert_eq!(ids(&app), ["musica", "sena"]);
    app.probe_choices.clear();
    assert!(ids(&app).is_empty());
    let (recipes, hint) = app
        .patch_choices("game", &identities(&app, "game"))
        .unwrap();
    assert!(recipes.is_empty());
    assert_eq!(
        hint,
        tr!("补丁目录中没有适用于这部作品和当前模拟器的补丁，可以选择本地脚本。")
    );
    let (recipes, hint) = app.patch_choices("game", &[]).unwrap();
    assert!(recipes.is_empty());
    assert_eq!(hint, tr!("先在 游戏设置→作品资料 关联 VNDB 作品"));
}

#[test]
fn metadata_sync_starts_immediately_without_network_gate() {
    let root = tempfile::tempdir().unwrap();
    let mut app = controller(root.path());
    let (runtime, _commands, _completions) = MetadataRuntime::scripted();
    app.metadata = runtime;
    app.sync_metadata().unwrap();
    assert_eq!(app.pending_metadata.len(), 1);
    assert!(app.network_view(0).syncing);
}

#[test]
fn library_refresh_scans_locally_and_only_submits_catalog_sync_with_permission() {
    {
        let root = tempfile::tempdir().unwrap();
        let mut app = controller(&root.path().join("manager"));
        app.metadata_catalog = None;
        let (runtime, commands, completions) = MetadataRuntime::scripted();
        app.metadata = runtime;
        app.set_host_wake(std::sync::Arc::new(|| {}));
        settle_background(&mut app);

        let folder = root.path().join("games");
        fs::create_dir(&folder).unwrap();
        app.add_game_directory(&folder).unwrap();
        settle_background(&mut app);
        assert!(app.library.list_games().unwrap().is_empty());
        assert!(
            commands.try_recv().is_err(),
            "startup and folder add must not sync"
        );

        let game = folder.join("new-game");
        write_game(&game);
        let refreshing = app.refresh_library().unwrap();
        assert_eq!(refreshing.library.prepare_state, "scanning");
        assert!(refreshing.network.syncing);
        settle_background(&mut app);
        let games = app.library.list_games().unwrap();
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].family_id.as_deref(), Some("fvp"));

        let command = commands.try_recv().unwrap();
        assert!(command.case_identity.is_empty());
        assert!(command.access_token.is_none());
        assert!(matches!(
            command.kind,
            MetadataCommandKind::Sync { base_url, .. } if base_url == OFFICIAL_CORE_REPOSITORY
        ));
        let files = runtime_files(compatibility_json(""), "");
        completions
            .send(crate::metadata_runtime::MetadataCompletion {
                request_id: command.request_id,
                case_identity: command.case_identity,
                provider: command.provider,
                result: Ok(MetadataPayload::Synced(Box::new(SyncOutcome::Updated {
                    index: index(1, &files),
                    etag: Some("\"refresh\"".into()),
                    files,
                }))),
            })
            .unwrap();
        let synchronized = app.poll_platform().unwrap().unwrap();
        assert!(!synchronized.network.syncing);
        assert_eq!(synchronized.library.games.len(), 1);
        let record = app
            .library
            .app_state::<SyncRecord>(METADATA_SYNC_KEY)
            .unwrap()
            .unwrap();
        assert_eq!(record.etag.as_deref(), Some("\"refresh\""));
        assert!(commands.try_recv().is_err(), "unexpected metadata request");
    }
}

#[test]
fn library_refresh_reuses_in_flight_sync_and_keeps_remote_failure_separate() {
    let root = tempfile::tempdir().unwrap();
    let mut app = controller(&root.path().join("manager"));
    let (runtime, commands, completions) = MetadataRuntime::scripted();
    app.metadata = runtime;
    app.set_host_wake(std::sync::Arc::new(|| {}));
    settle_background(&mut app);
    let folder = root.path().join("games");
    fs::create_dir(&folder).unwrap();
    app.add_game_directory(&folder).unwrap();
    settle_background(&mut app);

    app.sync_metadata().unwrap();
    let command = commands.try_recv().unwrap();
    let game = folder.join("new-game");
    write_game(&game);
    let refreshing = app.refresh_library().unwrap();
    assert!(refreshing.network.syncing);
    assert_eq!(
        app.refresh_library().unwrap_err(),
        "SHINKI_EMU_PREPARE_BUSY"
    );
    assert_eq!(
        app.metadata_sync.request.as_deref(),
        Some(command.request_id.as_str())
    );
    assert!(commands.try_recv().is_err());

    let error =
        shinki_emu_metadata::MetadataError::Network("error sending request".into()).to_string();
    completions
        .send(crate::metadata_runtime::MetadataCompletion {
            request_id: command.request_id,
            case_identity: command.case_identity,
            provider: command.provider,
            result: Err(error.clone()),
        })
        .unwrap();
    settle_background(&mut app);
    let ready = app.model().unwrap();
    assert_eq!(ready.library.games.len(), 1);
    assert!(ready.library.prepare_detail.is_empty());
    assert!(!ready.network.syncing);
    assert!(ready.network.sync_status.contains(&error));
    assert!(
        !ready
            .notices
            .items
            .iter()
            .any(|notice| notice.code == "SHINKI_EMU_METADATA_NETWORK")
    );
    assert!(
        commands.try_recv().is_err(),
        "no duplicate or automatic retry"
    );

    drop(commands);
    let second_game = folder.join("second-game");
    write_game(&second_game);
    let refreshing = app.refresh_library().unwrap();
    assert_eq!(refreshing.library.prepare_state, "scanning");
    assert!(!refreshing.network.syncing);
    assert!(
        refreshing
            .network
            .sync_status
            .contains("SHINKI_EMU_METADATA_WORKER_DISCONNECTED")
    );
    settle_background(&mut app);
    assert_eq!(app.library.list_games().unwrap().len(), 2);
}

#[test]
fn catalog_network_failure_stays_in_settings_and_local_import_continues() {
    use crate::metadata_runtime::MetadataCompletion;

    let error =
        shinki_emu_metadata::MetadataError::Network("error sending request".into()).to_string();
    for cached in [false, true] {
        let root = tempfile::tempdir().unwrap();
        let mut app = controller(&root.path().join("manager"));
        app.metadata_catalog = None;
        if cached {
            let files = runtime_files(compatibility_json(""), "");
            app.apply_sync_outcome(SyncOutcome::Updated {
                index: index(1, &files),
                etag: Some("\"old\"".into()),
                files,
            })
            .unwrap();
        }
        let record = app.metadata_sync.record.clone();
        let (runtime, commands, completions) = MetadataRuntime::scripted();
        app.metadata = runtime;

        assert!(app.sync_metadata().unwrap().network.syncing);
        let command = commands.try_recv().unwrap();
        completions
            .send(MetadataCompletion {
                request_id: command.request_id,
                case_identity: command.case_identity,
                provider: command.provider,
                result: Err(error.clone()),
            })
            .unwrap();
        let failed = app.poll_platform().unwrap().unwrap();
        assert!(!failed.network.syncing);
        assert!(failed.network.sync_status.contains(&error));

        let game = root.path().join("local-game");
        super::recognition_tests::write_game(&game);
        let id = super::recognition_tests::import(&mut app, &game);
        assert_eq!(app.game(&id).unwrap().family_id.as_deref(), Some("fvp"));
        let imported = app.model().unwrap();
        assert!(imported.network.sync_status.contains(&error));
        for model in [&failed, &imported] {
            assert!(
                !model
                    .notices
                    .items
                    .iter()
                    .any(|notice| notice.code == "SHINKI_EMU_METADATA_NETWORK")
            );
        }
        assert_eq!(app.metadata_sync.record, record);
        assert_eq!(
            app.metadata_catalog
                .as_ref()
                .map(|catalog| catalog.index.generated_at_unix_ms),
            cached.then_some(1),
        );

        let retry = app.sync_metadata().unwrap();
        assert!(retry.network.syncing);
        assert!(!retry.network.sync_status.contains(&error));
    }
}

#[test]
fn rejected_update_keeps_the_previous_catalog_and_sync_record() {
    let root = tempfile::tempdir().unwrap();
    let mut app = controller(root.path());
    let first = runtime_files(compatibility_json(""), "");
    app.apply_sync_outcome(SyncOutcome::Updated {
        index: index(1, &first),
        etag: Some("\"one\"".into()),
        files: first,
    })
    .unwrap();
    assert_eq!(app.snackbar.view().text, "元数据已更新");
    let serial = app.snackbar.view().serial;
    let record = app.metadata_sync.record.clone();
    assert_eq!(record.etag.as_deref(), Some("\"one\""));

    let second = runtime_files(compatibility_json(&entry("r1", MUSICA, "perfect")), "");
    let mut tampered = second.clone();
    tampered[0].1.push(b' ');
    let error = app
        .apply_sync_outcome(SyncOutcome::Updated {
            index: index(2, &second),
            etag: Some("\"two\"".into()),
            files: tampered,
        })
        .unwrap_err();
    assert!(
        error.starts_with("SHINKI_EMU_METADATA_HASH_MISMATCH"),
        "{error}"
    );
    let kept = app.metadata_catalog.as_ref().unwrap();
    assert_eq!(kept.index.generated_at_unix_ms, 1);
    assert!(kept.compatibility.entries.is_empty());
    assert_eq!(app.metadata_sync.record, record);
    assert_eq!(app.snackbar.view().serial, serial);

    app.apply_sync_outcome(SyncOutcome::Unchanged).unwrap();
    assert_eq!(app.snackbar.view().serial, serial);
    drop(app);
    let reopened = controller(root.path());
    assert_eq!(
        reopened.metadata_sync.record.etag.as_deref(),
        Some("\"one\"")
    );
    assert_eq!(
        reopened.metadata_catalog.as_ref().unwrap().source,
        MetadataSource::Synchronized
    );
}

#[test]
fn reports_on_another_target_are_not_reused() {
    let root = tempfile::tempdir().unwrap();
    let mut app = controller(root.path());
    let mut foreign: serde_json::Value =
        serde_json::from_str(&entry("r1", MUSICA, "perfect")).unwrap();
    foreign["platform"] = if host_compatibility_target().0 == "windows" {
        "linux"
    } else {
        "windows"
    }
    .into();
    foreign["variant"] = "desktop".into();
    app.metadata_catalog = Some(catalog_with(root.path(), &[foreign.to_string()], ""));
    linked_game(&mut app, "game", Some(MUSICA));
    let linked = identities(&app, "game");
    assert_eq!(
        app.compatibility_match("game", &linked),
        CompatibilityMatch::NoRecord {
            release_id: "r1".into()
        }
    );
    assert!(app.compat_view("game", &linked, 2).status.is_empty());
}

#[test]
fn unbound_patch_catalog_is_rejected_before_selection() {
    let root = tempfile::tempdir().unwrap();
    let directory = root.path().join("catalog");
    let mut tree = files(compatibility_json(""), "");
    let file = tree
        .iter_mut()
        .find(|(path, _)| path == "patches-v2.json")
        .unwrap();
    let mut catalog: serde_json::Value = serde_json::from_slice(&file.1).unwrap();
    catalog["entries"][0]["releases"] = serde_json::json!([]);
    file.1 = serde_json::to_vec(&catalog).unwrap();
    crate::metadata_cache::tests::write_tree(&directory, 1, &tree);
    assert!(MetadataCatalog::load(&directory, MetadataSource::Bundled).is_err());
    let mut app = controller(root.path());
    linked_game(&mut app, "game", Some(MUSICA));
    app.patch_game_id = Some("game".into());
    assert!(app.select_patch_recipe("musica-eden-cn").is_err());
}
