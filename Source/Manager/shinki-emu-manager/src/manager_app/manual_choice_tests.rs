use super::*;
use crate::manager_app::recognition_tests::{install_fixture, open, settle};
use shinki_emu_manager_core::detection::{DeclaredMatch, EngineDetection};

const GAME: &str = "game";
const PLUGIN: &str = "test.logical";

fn setup(root: &Path, legacy_binding: bool, detections: &[EngineDetection]) -> PathBuf {
    let data = root.join("manager");
    install_fixture(
        &data,
        "test.container",
        "unrecognized",
        &[(PLUGIN, "fvp")],
        &core_package::tests::host_test_library(),
    );
    let location = root.join("game");
    fs::create_dir(&location).unwrap();
    fs::write(location.join("engine.id"), b"no host format signature").unwrap();
    let mut app = open(&data);
    app.library
        .add_game(&GameRecord {
            game_id: GAME.into(),
            title: "Unrecognized game".into(),
            user_title: None,
            location: location.to_str().unwrap().into(),
            family_id: None,
            content_fingerprint: None,
            added_at_unix_ms: 1,
        })
        .unwrap();
    if legacy_binding {
        app.library
            .select_game_emulator(GAME, "fvp", PLUGIN)
            .unwrap();
        app.library
            .set_app_state(&format!("manual-core:{GAME}"), PLUGIN)
            .unwrap();
    }
    app.library
        .set_app_state(&format!("recognition:{GAME}"), detections)
        .unwrap();
    data
}

fn assert_unavailable(app: &mut ShinkiEmuManagerController) {
    assert!(app.plugin_available(PLUGIN));
    let model = app.model().unwrap();
    assert!(model.selection.emulator_choices.is_empty());
    assert!(model.game_settings.emulator_choices.is_empty());
    assert!(model.selection.game.engine_id.is_empty());
    assert!(model.selection.game.emulator_id.is_empty());
    assert!(model.game_settings.emulator_id.is_empty());
    assert!(model.game_settings.fields.is_empty());
    assert!(!model.selection.game.missing_core);
    assert!(!model.selection.game.launchable);
    assert_eq!(
        app.set_game_emulator(GAME, PLUGIN).unwrap_err(),
        "SHINKI_EMU_EMULATOR_SELECTION_INVALID"
    );
    assert_eq!(
        app.prepare_game_configuration(GAME).unwrap_err(),
        "SHINKI_EMU_EMULATOR_SELECTION_REQUIRED"
    );
    assert_eq!(
        app.set_game_config(GAME, "launch_mode", "title")
            .unwrap_err(),
        "SHINKI_EMU_EMULATOR_SELECTION_REQUIRED"
    );
    assert_eq!(
        app.launch(GAME).unwrap_err(),
        "SHINKI_EMU_FAMILY_PROBE_REQUIRED"
    );
    assert!(app.native_action.is_none());
    assert!(app.active.is_none());
    assert!(app.registry.descriptors().next().is_none());
}

#[test]
fn unrecognized_game_cannot_choose_an_installed_implementation() {
    let root = tempfile::tempdir().unwrap();
    let data = setup(root.path(), false, &[]);
    let mut app = open(&data);
    app.set_host_wake(std::sync::Arc::new(|| {}));
    settle(&mut app);
    assert_unavailable(&mut app);
}

#[test]
fn old_manual_binding_and_declaration_cannot_bypass_recognition_on_reopen() {
    let root = tempfile::tempdir().unwrap();
    let detection = EngineDetection {
        family_id: "fvp".into(),
        format: String::new(),
        declared: Some(DeclaredMatch {
            rules_key: "old-package-rule".into(),
            plugin_ids: vec![PLUGIN.into()],
        }),
    };
    let data = setup(root.path(), true, &[detection]);
    let mut app = open(&data);
    assert!(
        app.selected_emulator(GAME).unwrap().is_none(),
        "the old binding must already be ignored before startup scans"
    );
    app.set_host_wake(std::sync::Arc::new(|| {}));
    settle(&mut app);
    assert_unavailable(&mut app);
    assert_eq!(
        app.library
            .game_settings(GAME)
            .unwrap()
            .unwrap()
            .emulator_id
            .as_deref(),
        Some(PLUGIN)
    );
}

#[test]
fn a_replaced_logical_id_cannot_use_a_binding_from_another_family() {
    let root = tempfile::tempdir().unwrap();
    let data = setup(root.path(), false, &[]);
    let mut app = open(&data);
    app.set_host_wake(std::sync::Arc::new(|| {}));
    settle(&mut app);
    app.library
        .select_game_emulator(GAME, "cmvs", PLUGIN)
        .unwrap();
    app.set_recognition(
        GAME,
        vec![
            EngineDetection {
                family_id: "cmvs".into(),
                format: "cmvs.ps2a".into(),
                declared: None,
            },
            EngineDetection {
                family_id: "fvp".into(),
                format: "fvp.hcb".into(),
                declared: None,
            },
        ],
    )
    .unwrap();

    let model = app.model().unwrap();
    assert!(model.selection.game.emulator_id.is_empty());
    assert!(!model.selection.game.launchable);
    assert_eq!(
        app.prepare_game_configuration(GAME).unwrap_err(),
        "SHINKI_EMU_EMULATOR_SELECTION_REQUIRED"
    );
    assert_eq!(
        app.launch(GAME).unwrap_err(),
        "SHINKI_EMU_FAMILY_PROVIDER_SELECTION_REQUIRED"
    );
    assert!(app.native_action.is_none());
    assert!(app.registry.descriptors().next().is_none());
    assert_eq!(
        app.library
            .game_settings(GAME)
            .unwrap()
            .unwrap()
            .emulator_id
            .as_deref(),
        Some(PLUGIN)
    );
    assert_eq!(app.game(GAME).unwrap().family_id.as_deref(), Some("cmvs"));

    let model = app.set_game_emulator(GAME, PLUGIN).unwrap();
    assert_eq!(model.selection.game.engine_id, "fvp");
    assert!(model.selection.game.launchable);
}
