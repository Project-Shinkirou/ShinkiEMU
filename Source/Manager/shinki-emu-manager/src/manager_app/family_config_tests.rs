use super::*;
use shinki_emu_abi as abi;
use std::sync::Arc;

fn configuration_provider(
    configure: impl FnOnce(&mut crate::test_native::Fixture),
) -> shinki_emu_manager_core::LoadedFamilyPlugin {
    let mut fixture = crate::test_native::Fixture::new(PLUGIN, "musica", "config.test");
    fixture.config = true;
    configure(&mut fixture);
    crate::test_native::install(0, fixture)
}

fn configuration_candidate() -> Candidate {
    Candidate {
        plugin_id: PLUGIN.into(),
        family_id: "musica".into(),
    }
}

fn configuration_controller(root: &std::path::Path) -> ShinkiEmuManagerController {
    configured_controller(root, |_| {})
}

/// Controller with one registered fixture core and one game bound to it;
/// `configure` adjusts the fixture before it is installed on the owner.
pub(in crate::manager_app) fn configured_controller(
    root: &std::path::Path,
    configure: impl FnOnce(&mut crate::test_native::Fixture) + Send + 'static,
) -> ShinkiEmuManagerController {
    super::super::recognition_tests::manifest(
        root,
        PLUGIN,
        "configuration",
        b"explicitly registered ABI configuration fixture",
    );
    let mut controller = ShinkiEmuManagerController::open_library(
        root.to_path_buf(),
        crate::stage_renderer::FrameMailbox::new(),
        Vec::new(),
    )
    .unwrap();
    controller.set_host_wake(Arc::new(|| {}));
    crate::manager_app::probe_state_tests::settle_background(&mut controller);
    controller
        .registry
        .register_provider(move || configuration_provider(configure))
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while controller.registry.descriptor(PLUGIN).is_none() {
        controller.poll_platform().unwrap();
        assert!(
            Instant::now() < deadline,
            "provider metadata did not arrive"
        );
        std::thread::yield_now();
    }
    let location = root.join("game");
    std::fs::create_dir_all(&location).unwrap();
    controller
        .library
        .add_game(&GameRecord {
            game_id: "game".into(),
            title: "Configuration test".into(),
            user_title: None,
            location: location.to_str().unwrap().into(),
            family_id: Some("musica".into()),
            content_fingerprint: None,
            added_at_unix_ms: 1,
        })
        .unwrap();
    controller.selected_case_id = Some("game".into());
    controller
        .set_recognition(
            "game",
            vec![shinki_emu_manager_core::detection::EngineDetection {
                family_id: "musica".into(),
                format: "config.test".into(),
                declared: None,
            }],
        )
        .unwrap();
    controller
}

#[test]
fn form_parses_full_width_numeric_values_and_rejects_non_finite_or_wrong_enum() {
    let mut field = ConfigField {
        id: "count".into(),
        label: "Count".into(),
        group: "Test".into(),
        kind: ConfigKind::Integer {
            min: i64::MIN,
            max: i64::MAX,
        },
        default: ConfigValue::Integer(0),
        description: String::new(),
        choice_labels: Vec::new(),
        flags: Default::default(),
        step: None,
        unit: String::new(),
    };
    assert_eq!(
        parse_config_value(&field, &i64::MAX.to_string()).unwrap(),
        ConfigValue::Integer(i64::MAX)
    );
    assert!(parse_config_value(&field, "9223372036854775808").is_err());
    field.kind = ConfigKind::Number {
        min: -1.0,
        max: 1.0,
    };
    assert_eq!(
        parse_config_value(&field, "-0.25").unwrap(),
        ConfigValue::Number(-0.25)
    );
    assert!(parse_config_value(&field, "NaN").is_err());
    field.kind = ConfigKind::Enum {
        choices: vec!["shift_jis".into(), "gbk".into()],
    };
    assert!(parse_config_value(&field, "utf8").is_err());
    field.choice_labels = vec!["Shift-JIS（日文原版）".into(), "GBK（简体中文）".into()];
    assert_eq!(
        parse_config_value(&field, "GBK（简体中文）").unwrap(),
        ConfigValue::Enum("gbk".into())
    );
    assert_eq!(
        parse_config_value(&field, "gbk").unwrap(),
        ConfigValue::Enum("gbk".into())
    );
    assert_eq!(
        display_config_value(&field, &ConfigValue::Enum("shift_jis".into())),
        "Shift-JIS（日文原版）"
    );
    assert_eq!(
        display_config_value(&field, &ConfigValue::Bool(false)),
        "false"
    );
}

// Presets only accept catalogued core ids, so the fixture core borrows one.
const PLUGIN: &str = "shinki.emu.musica";

fn overrides(controller: &ShinkiEmuManagerController, game_id: &str) -> Vec<ConfigEntry> {
    controller
        .library
        .family_overrides(PLUGIN, game_id)
        .unwrap()
}

fn field<'a>(fields: &'a [ConfigFieldViewModel], key: &str) -> &'a ConfigFieldViewModel {
    fields.iter().find(|field| field.key == key).unwrap()
}

#[test]
fn deferred_enum_profile_reaches_native_open_and_is_consumed_only_once() {
    let root = tempfile::tempdir().unwrap();
    let calls = Arc::new(parking_lot::Mutex::new(Vec::new()));
    let native_calls = calls.clone();
    let mut app = configured_controller(root.path(), move |fixture| fixture.calls = native_calls);
    let game = app.game("game").unwrap();
    fs::write(
        Path::new(&game.location).join("shinki-patch-result.json"),
        serde_json::to_vec(&serde_json::json!({
            "schema": "shinki.emu.file_patch.v1",
            "profile": { "plugin_id": PLUGIN, "configuration": { "launch_mode": "title" } }
        }))
        .unwrap(),
    )
    .unwrap();
    let profile = shinki_emu_patch::OutputProfile {
        plugin_id: PLUGIN.into(),
        configuration: BTreeMap::from([("launch_mode".into(), "title".into())]),
        required_capabilities: 0,
    };
    app.apply_import_profile("game", vec![configuration_candidate()], 0, &profile)
        .unwrap();
    assert_eq!(
        app.model().unwrap().game_settings.configuration_state,
        "unprepared"
    );
    app.set_host_wake(Arc::new(|| {}));
    app.window_state = Some(WindowState {
        width: 1,
        height: 1,
        scale_factor: 1.0,
        focused: true,
        visible: true,
        suspended: false,
    });
    app.launch("game").unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while !app.active.as_ref().is_some_and(|active| active.opened) {
        app.poll_platform().unwrap();
        assert!(
            Instant::now() < deadline,
            "native open did not complete: {}",
            app.diagnostic
        );
        std::thread::yield_now();
    }
    assert_eq!(
        calls
            .lock()
            .iter()
            .find(|call| call.name == "open")
            .unwrap()
            .key,
        "launch_mode=title"
    );
    assert!(
        app.library
            .app_state::<BTreeMap<String, String>>("pending-patch-configuration:game")
            .unwrap()
            .is_none()
    );
    app.leave_game().unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while app.active.is_some() {
        app.poll_platform().unwrap();
        assert!(Instant::now() < deadline, "native session did not close");
        std::thread::yield_now();
    }
    app.set_game_config("game", "launch_mode", "direct")
        .unwrap();
    app.prepare_game_configuration("game").unwrap();
    super::super::recognition_tests::settle(&mut app);
    assert_eq!(
        overrides(&app, "game")[0].value,
        ConfigValue::Enum("direct".into())
    );
}

#[test]
fn game_config_uses_saved_selection_without_a_cached_candidate() {
    let root = tempfile::tempdir().unwrap();
    let mut controller = configuration_controller(root.path());
    controller.clear_probe_state("game").unwrap();
    let settings = controller.model().unwrap().game_settings;
    assert_eq!(settings.configuration_state, "ready");
    assert_eq!(field(&settings.fields, "launch_mode").value, "direct");
    let model = controller
        .set_game_config("game", "launch_mode", "title")
        .unwrap();
    assert_eq!(
        overrides(&controller, "game"),
        [ConfigEntry {
            id: "launch_mode".into(),
            value: ConfigValue::Enum("title".into()),
        }]
    );
    assert!(overrides(&controller, "").is_empty());
    let launch_mode = field(&model.game_settings.fields, "launch_mode");
    assert!(launch_mode.overridden);
    assert_eq!(launch_mode.value, "title");
    assert_eq!(launch_mode.display_value, "标题菜单启动");
    assert_eq!(launch_mode.option_values, ["direct", "title"]);
    assert_eq!(launch_mode.options, ["直接进入脚本", "标题菜单启动"]);
    assert_eq!(launch_mode.kind, "enum");

    let model = controller.reset_game_config("game", "launch_mode").unwrap();
    assert!(overrides(&controller, "game").is_empty());
    let launch_mode = field(&model.game_settings.fields, "launch_mode");
    assert!(!launch_mode.overridden);
    assert_eq!(launch_mode.value, "direct");
}

#[test]
fn invalid_or_unknown_values_leave_storage_unchanged() {
    let root = tempfile::tempdir().unwrap();
    let mut controller = configuration_controller(root.path());
    controller
        .set_game_config("game", "launch_mode", "title")
        .unwrap();
    let before = overrides(&controller, "game");
    assert_eq!(
        controller
            .set_game_config("game", "launch_mode", "menu")
            .unwrap_err(),
        "SHINKI_EMU_FAMILY_CONFIG: launch_mode: invalid value"
    );
    assert!(controller.set_game_config("game", "missing", "1").is_err());
    assert_eq!(overrides(&controller, "game"), before);
}

#[test]
fn emulator_defaults_are_inherited_by_games_without_marking_them_overridden() {
    let root = tempfile::tempdir().unwrap();
    let mut controller = configuration_controller(root.path());
    controller.select_emulator_defaults(PLUGIN).unwrap();
    let model = controller
        .set_emulator_default(PLUGIN, "launch_mode", "标题菜单启动")
        .unwrap();
    assert!(field(&model.cores.default_fields, "launch_mode").overridden);
    assert_eq!(model.cores.default_plugin, PLUGIN);
    let inherited = field(&model.game_settings.fields, "launch_mode");
    assert_eq!(inherited.value, "title");
    assert!(!inherited.overridden);
    assert!(overrides(&controller, "game").is_empty());

    controller
        .reset_emulator_default(PLUGIN, "launch_mode")
        .unwrap();
    assert!(overrides(&controller, "").is_empty());
}

#[test]
fn configuration_changes_are_rejected_while_a_game_runs() {
    let root = tempfile::tempdir().unwrap();
    let mut controller = configuration_controller(root.path());
    controller.active = Some(owner::ActiveSessionView::opening(1, "game".into()));
    let results = [
        controller.set_game_config("game", "launch_mode", "title"),
        controller.reset_game_config("game", "launch_mode"),
        controller.set_emulator_default(PLUGIN, "launch_mode", "title"),
        controller.set_game_emulator("game", PLUGIN),
        controller.set_render_preference("game", None),
        controller.set_gamepad_binding("south", "enter"),
        controller.set_game_gamepad_binding("game", "south", "enter"),
        controller.set_game_input_override("game", true),
        controller.reset_gamepad_bindings(),
    ];
    controller.active = None;
    for result in results {
        assert_eq!(
            result.unwrap_err(),
            "SHINKI_EMU_FAMILY_SESSION_ALREADY_ACTIVE"
        );
    }
    assert!(overrides(&controller, "game").is_empty());
}

#[test]
fn custom_render_outside_the_emulator_range_is_rejected_without_storing() {
    use shinki_emu_manager_core::RenderPreference;
    let root = tempfile::tempdir().unwrap();
    let mut controller = configured_controller(root.path(), |fixture| {
        fixture.capabilities |= shinki_emu_abi::CAP_RENDER_EXTENT;
        fixture.render = shinki_emu_abi::RenderExtentSupport {
            min: shinki_emu_abi::Extent {
                width: 320,
                height: 180,
            },
            max: shinki_emu_abi::Extent {
                width: 3840,
                height: 2160,
            },
            default: shinki_emu_abi::Extent::default(),
            flags: 0,
            reserved: 0,
        };
    });
    controller
        .set_render_preference("game", Some(RenderPreference::Preset { height: 1440 }))
        .unwrap();
    assert_eq!(
        controller
            .set_render_preference(
                "game",
                Some(RenderPreference::Custom {
                    width: 5000,
                    height: 5000,
                }),
            )
            .unwrap_err(),
        "SHINKI_EMU_RENDER_EXTENT_UNSUPPORTED"
    );
    let stored = controller.library.game_settings("game").unwrap().unwrap();
    assert_eq!(
        stored.render,
        Some(RenderPreference::Preset { height: 1440 })
    );
    let model = controller
        .set_render_preference(
            "game",
            Some(RenderPreference::Custom {
                width: 2560,
                height: 1440,
            }),
        )
        .unwrap();
    assert!(model.game_settings.render.supported);
    assert_eq!(model.game_settings.render.mode, "custom");
    assert_eq!(model.game_settings.render.min, "320×180");
    assert_eq!(model.game_settings.render.max, "3840×2160");
    controller.set_render_preference("game", None).unwrap();
    assert_eq!(
        controller
            .library
            .game_settings("game")
            .unwrap()
            .unwrap()
            .render,
        None
    );
}

#[test]
fn emulator_render_default_is_validated_and_followed_by_games() {
    use shinki_emu_manager_core::RenderPreference;
    let root = tempfile::tempdir().unwrap();
    let mut controller = configuration_controller(root.path());
    let settings = shinki_emu_manager_core::GameSettings::default();
    assert_eq!(
        controller
            .effective_render_preference(PLUGIN, &settings)
            .unwrap(),
        RenderPreference::Adaptive
    );
    assert_eq!(
        controller
            .set_emulator_render_default(
                PLUGIN,
                RenderPreference::Custom {
                    width: 1280,
                    height: 720,
                },
            )
            .unwrap_err(),
        "SHINKI_EMU_RENDER_EXTENT_UNSUPPORTED"
    );
    controller
        .set_emulator_render_default(PLUGIN, RenderPreference::Adaptive)
        .unwrap();
    assert_eq!(
        controller
            .effective_render_preference(PLUGIN, &settings)
            .unwrap(),
        RenderPreference::Adaptive
    );
    let pinned = shinki_emu_manager_core::GameSettings {
        render: Some(RenderPreference::Default),
        ..settings
    };
    assert_eq!(
        controller
            .effective_render_preference(PLUGIN, &pinned)
            .unwrap(),
        RenderPreference::Default
    );
}

#[test]
fn adaptive_launch_requests_the_physical_game_viewport_on_first_open() {
    let root = tempfile::tempdir().unwrap();
    let mut controller = configured_controller(root.path(), |fixture| {
        fixture.capabilities |= shinki_emu_abi::CAP_RENDER_EXTENT;
        fixture.render = shinki_emu_abi::RenderExtentSupport {
            min: shinki_emu_abi::Extent {
                width: 1,
                height: 1,
            },
            max: shinki_emu_abi::Extent {
                width: 640,
                height: 480,
            },
            flags: shinki_emu_abi::RENDER_PRESERVE_ASPECT,
            ..Default::default()
        };
    });
    let (wake, woken) = crossbeam_channel::unbounded();
    controller.set_host_wake(Arc::new(move || {
        let _ = wake.send(());
    }));
    controller
        .set_window_state(WindowState {
            width: 240,
            height: 108,
            scale_factor: 3.0,
            focused: true,
            visible: true,
            suspended: false,
        })
        .unwrap();
    controller.set_game_viewport(Some((232, 104)));
    controller.launch("game").unwrap();
    pump_until(&mut controller, &woken, |controller| {
        controller
            .active
            .as_ref()
            .is_some_and(|active| active.opened)
    });
    let surface = controller
        .library
        .game_settings("game")
        .unwrap()
        .unwrap()
        .last_surface
        .unwrap();
    assert_eq!((surface.raster_width, surface.raster_height), (232, 104));
}

#[test]
fn game_relative_paths_are_stored_relative_only_inside_the_game_directory() {
    let root = tempfile::tempdir().unwrap();
    let game = root.path().join("game");
    std::fs::create_dir_all(game.join("data")).unwrap();
    std::fs::write(game.join("data").join("key.toml"), b"").unwrap();
    std::fs::write(root.path().join("outside.toml"), b"").unwrap();
    let inside = canonical_config_path(&game.join("data").join("key.toml")).unwrap();
    assert_eq!(
        config_path_value(&inside, &game, true).unwrap(),
        Path::new("data").join("key.toml").to_str().unwrap()
    );
    let absolute = config_path_value(&inside, &game, false).unwrap();
    assert!(Path::new(&absolute).is_absolute());
    let outside = canonical_config_path(&root.path().join("outside.toml")).unwrap();
    let outside = config_path_value(&outside, &game, true).unwrap();
    assert!(Path::new(&outside).is_absolute());
}

const PALETTE_EXTENSIONS: &[abi::Bytes] = &[abi::Bytes::from_static(b"pal")];
static PALETTE_PATHS: [abi::ConfigPathFieldV1; 1] = [abi::ConfigPathFieldV1 {
    field_id: abi::Bytes::from_static(b"palette_file"),
    filter_label: abi::Bytes::from_static(b"Palette"),
    extensions: PALETTE_EXTENSIONS.as_ptr(),
    extension_count: PALETTE_EXTENSIONS.len(),
    validate: Some(validate_palette),
}];
static PALETTE_OPTIONS: abi::ConfigPathsV1 = abi::ConfigPathsV1 {
    header: abi::ConfigPathsV1::HEADER,
    fields: PALETTE_PATHS.as_ptr(),
    count: PALETTE_PATHS.len(),
};

unsafe extern "C" fn validate_palette(path: abi::Bytes, error: *mut abi::Error) -> abi::Status {
    let valid = std::thread::current().name() == Some("shinki-family-owner")
        && unsafe { path.text(abi::MAX_CONFIG_PATH_BYTES) }
            .ok()
            .map(Path::new)
            .filter(|path| path.is_absolute())
            .and_then(|path| fs::read_to_string(path).ok())
            .and_then(|text| {
                text.strip_prefix('#')
                    .and_then(|hex| u32::from_str_radix(hex, 16).ok())
            })
            .is_some_and(|color| color <= 0xffffff);
    if valid {
        abi::OK
    } else {
        if let Some(error) = unsafe { error.as_mut() } {
            error.set(
                "SHINKI_EMU_TEST_PALETTE",
                "expected a hexadecimal RGB color",
            );
        }
        abi::INVALID_ARGUMENT
    }
}

#[test]
fn config_path_picker_waits_for_the_core_before_overwriting_the_saved_path() {
    let root = tempfile::tempdir().unwrap();
    let mut controller = configured_controller(root.path(), |fixture| {
        fixture.path_field = true;
        fixture.config_paths = Some(&PALETTE_OPTIONS);
    });
    let pick = controller.config_path_pick("game", "palette_file").unwrap();
    assert!(!pick.directory);
    assert_eq!(pick.filter.unwrap().extensions, ["pal"]);

    let (wake, woken) = crossbeam_channel::unbounded();
    controller.set_host_wake(Arc::new(move || {
        let _ = wake.send(());
    }));
    let valid = root.path().join("game").join("valid.pal");
    fs::write(&valid, "#112233").unwrap();
    controller
        .set_config_path("game", "palette_file", &valid)
        .unwrap();
    assert!(overrides(&controller, "game").is_empty());
    pump_until(&mut controller, &woken, |c| c.pending_config_path.is_none());
    let accepted = overrides(&controller, "game");
    assert_eq!(
        accepted,
        [ConfigEntry {
            id: "palette_file".into(),
            value: ConfigValue::String("valid.pal".into()),
        }]
    );

    let invalid = root.path().join("invalid.pal");
    fs::write(&invalid, "not a palette").unwrap();
    controller
        .set_config_path("game", "palette_file", &invalid)
        .unwrap();
    pump_until(&mut controller, &woken, |c| c.pending_config_path.is_none());
    assert_eq!(overrides(&controller, "game"), accepted);
    let fields = controller.game_config_fields("game").unwrap();
    assert!(!field(&fields, "palette_file").error.is_empty());
}

#[test]
fn config_path_picker_preserves_v3_paths_without_optional_metadata() {
    let root = tempfile::tempdir().unwrap();
    let mut controller = configured_controller(root.path(), |fixture| fixture.path_field = true);
    let pick = controller.config_path_pick("game", "palette_file").unwrap();
    assert!(!pick.directory && pick.filter.is_none());

    let arbitrary_file = root.path().join("game").join("unfiltered.data");
    fs::write(&arbitrary_file, "no format to check").unwrap();
    controller
        .set_config_path("game", "palette_file", &arbitrary_file)
        .unwrap();
    assert_eq!(
        overrides(&controller, "game"),
        [ConfigEntry {
            id: "palette_file".into(),
            value: ConfigValue::String("unfiltered.data".into()),
        }]
    );
}

#[test]
fn gamepad_changes_persist_and_game_overrides_copy_the_global_mapping() {
    let root = tempfile::tempdir().unwrap();
    {
        let mut controller = configuration_controller(root.path());
        controller.set_gamepad_binding("south", "space").unwrap();
        controller.set_gamepad_deadzone("high").unwrap();
        assert!(
            controller
                .set_gamepad_binding("south", "not-a-key")
                .is_err()
        );
        assert!(controller.set_gamepad_deadzone("huge").is_err());
        let model = controller.set_game_input_override("game", true).unwrap();
        assert!(model.game_settings.input_override);
        let model = controller
            .set_game_gamepad_binding("game", "south", "enter")
            .unwrap();
        let south = |bindings: &[shinki_emu_manager_ui_slint::GamepadBindingViewModel]| {
            bindings
                .iter()
                .find(|binding| binding.id == "south")
                .unwrap()
                .key
                .clone()
        };
        assert_eq!(south(&model.game_settings.bindings), "enter");
        assert_eq!(south(&model.settings.bindings), "space");
    }
    let mut controller = configuration_controller(root.path());
    let global = controller.input_mapping();
    assert_eq!(global.deadzone, GamepadDeadzone::High);
    assert_eq!(global.gamepad[&GamepadInput::South], "space");
    let game = controller.game_input_mapping("game").unwrap();
    assert_eq!(game.gamepad[&GamepadInput::South], "enter");
    controller.reset_gamepad_bindings().unwrap();
    assert_eq!(
        controller.input_mapping().gamepad,
        default_vn_preset().gamepad
    );
    controller.set_game_input_override("game", false).unwrap();
    assert_eq!(
        controller.game_input_mapping("game").unwrap(),
        controller.input_mapping()
    );
}

#[test]
fn filter_changes_keep_the_last_accepted_chain_after_activation_failure() {
    use shinki_emu_manager::{FilterApplyState, FilterChainEdit};
    use shinki_emu_manager_core::{FilterSettings, FilterStage};

    let root = tempfile::tempdir().unwrap();
    let mut controller = configuration_controller(root.path());
    let mut applied = |_: &FilterSettings| Ok(FilterApplyState::Applied);
    let mut defer = |_: &FilterSettings| Ok(FilterApplyState::Deferred);
    controller
        .set_filter_preset("sharpen", &mut applied)
        .unwrap();
    controller
        .set_filter_parameter("filter.strength", "0.6", &mut applied)
        .unwrap();
    let saved = controller.library.filter_settings().unwrap().unwrap();

    assert!(
        controller
            .set_filter_parameter("filter.strength", "0.8", &mut |_| {
                Err("SHINKI_EMU_FILTER_COMPILE: rejected".into())
            })
            .is_err()
    );
    assert_eq!(controller.filter_settings, saved);
    assert_eq!(
        controller.library.filter_settings().unwrap().unwrap(),
        saved
    );

    controller
        .edit_filter_chain(FilterChainEdit::Add("scale2x"), &mut defer)
        .unwrap();
    controller
        .edit_filter_chain(FilterChainEdit::Move { from: 1, to: 0 }, &mut defer)
        .unwrap();
    assert_eq!(
        controller.filter_settings.stages,
        [FilterStage::Scale2x, FilterStage::Sharpen { strength: 0.6 },]
    );
    assert_eq!(controller.filter_selected_stage, 0);
    assert!(
        controller
            .finish_filter_activation(false)
            .unwrap()
            .is_some()
    );
    assert_eq!(controller.filter_settings, saved);
    assert_eq!(
        controller.library.filter_settings().unwrap().unwrap(),
        saved
    );

    controller
        .edit_filter_chain(FilterChainEdit::Add("scale"), &mut applied)
        .unwrap();
    controller
        .set_filter_parameter("filter.scale", "1.5", &mut applied)
        .unwrap();
    assert!(
        controller
            .set_filter_parameter("filter.scale", "9", &mut applied)
            .is_err()
    );
    controller
        .edit_filter_chain(FilterChainEdit::Select(0), &mut applied)
        .unwrap();
    controller.reset_filter_parameters(&mut applied).unwrap();
    assert_eq!(
        controller.filter_settings.stages,
        [
            FilterStage::Sharpen { strength: 0.35 },
            FilterStage::Scale { scale: 1.5 },
        ]
    );
    controller
        .edit_filter_chain(FilterChainEdit::Remove(0), &mut applied)
        .unwrap();
    assert_eq!(controller.filter_selected_stage, 0);
    controller
        .set_filter_preset("anime4k", &mut applied)
        .unwrap();
    assert_eq!(
        controller
            .library
            .filter_settings()
            .unwrap()
            .unwrap()
            .stages,
        [FilterStage::LegacyAnime4k,]
    );
}

fn install_preset(controller: &mut ShinkiEmuManagerController, configuration: &str) {
    let directory = controller.data_dir.join("preset-catalog");
    let preset = format!(
        r#"{{"vn_id":"v17","release_id":"r1","emulator":"{PLUGIN}","summary":"推荐","configuration":{configuration}}}"#
    );
    let tree = crate::metadata_cache::tests::files(
        crate::metadata_cache::tests::compatibility_json(""),
        &preset,
    );
    let _ = fs::remove_dir_all(&directory);
    crate::metadata_cache::tests::write_tree(&directory, 1, &tree);
    controller.metadata_catalog = Some(
        crate::metadata_cache::MetadataCatalog::load(
            &directory,
            crate::metadata_cache::MetadataSource::Bundled,
        )
        .unwrap(),
    );
    controller
        .library
        .set_external_identity(&shinki_emu_manager_core::ExternalIdentityRecord {
            game_id: "game".into(),
            provider: "vndb".into(),
            remote_id: "v17".into(),
            provenance: "test".into(),
            linked_at_unix_ms: 1,
        })
        .unwrap();
}

#[test]
fn recommended_configuration_is_written_as_game_overrides() {
    let root = tempfile::tempdir().unwrap();
    let mut controller = configuration_controller(root.path());
    install_preset(&mut controller, r#"{"launch_mode":"title"}"#);
    let model = controller.apply_recommended_config("game").unwrap();
    assert!(model.game_settings.recommended_available);
    assert_eq!(model.game_settings.recommended_summary, "推荐");
    assert_eq!(
        overrides(&controller, "game"),
        [ConfigEntry {
            id: "launch_mode".into(),
            value: ConfigValue::Enum("title".into()),
        }]
    );
}

#[test]
fn recommended_configuration_with_unknown_field_restores_overrides() {
    let root = tempfile::tempdir().unwrap();
    let mut controller = configuration_controller(root.path());
    install_preset(
        &mut controller,
        r#"{"launch_mode":"direct","zz_unknown_field":"1"}"#,
    );
    assert_eq!(
        controller.apply_recommended_config("game").unwrap_err(),
        "SHINKI_EMU_PRESET_INVALID"
    );
    assert!(overrides(&controller, "game").is_empty());

    controller
        .set_game_config("game", "launch_mode", "title")
        .unwrap();
    let before = overrides(&controller, "game");
    install_preset(
        &mut controller,
        r#"{"launch_mode":"direct","zz_unknown_field":"1"}"#,
    );
    assert_eq!(
        controller.apply_recommended_config("game").unwrap_err(),
        "SHINKI_EMU_PRESET_INVALID"
    );
    assert_eq!(overrides(&controller, "game"), before);
}

pub(in crate::manager_app) fn launch_fixture(
    controller: &mut ShinkiEmuManagerController,
) -> crossbeam_channel::Receiver<()> {
    let (wake, woken) = crossbeam_channel::unbounded();
    controller.set_host_wake(std::sync::Arc::new(move || {
        let _ = wake.send(());
    }));
    controller
        .set_window_state(WindowState {
            width: 1280,
            height: 720,
            scale_factor: 1.0,
            focused: true,
            visible: true,
            suspended: false,
        })
        .unwrap();
    controller.launch("game").unwrap();
    woken
}

pub(in crate::manager_app) fn pump_until(
    controller: &mut ShinkiEmuManagerController,
    woken: &crossbeam_channel::Receiver<()>,
    done: impl Fn(&ShinkiEmuManagerController) -> bool,
) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !done(controller) {
        assert!(Instant::now() < deadline, "session state did not settle");
        if woken.recv_timeout(Duration::from_millis(8)).is_ok() {
            controller.poll_platform().unwrap();
        }
        if controller.runtime_deadline().is_some() {
            controller.advance_runtime().unwrap();
        }
    }
}

fn assert_configurable(controller: &mut ShinkiEmuManagerController, south: &str) {
    controller
        .set_game_config("game", "launch_mode", "title")
        .unwrap();
    controller.reset_game_config("game", "launch_mode").unwrap();
    controller
        .set_game_config("game", "launch_mode", "title")
        .unwrap();
    controller.set_game_emulator("game", PLUGIN).unwrap();
    controller
        .set_render_preference(
            "game",
            Some(shinki_emu_manager_core::RenderPreference::Adaptive),
        )
        .unwrap();
    controller.set_gamepad_binding("south", south).unwrap();
    controller.select_case("game").unwrap();
    assert_eq!(overrides(controller, "game").len(), 1);
    assert_eq!(
        controller
            .library
            .game_settings("game")
            .unwrap()
            .unwrap()
            .render,
        Some(shinki_emu_manager_core::RenderPreference::Adaptive)
    );
    assert_eq!(
        controller.input_mapping().gamepad[&GamepadInput::South],
        south
    );
}

enum Leave {
    Menu,
    Opening,
}

fn configuration_follows_leaving(leave: Leave) {
    let root = tempfile::tempdir().unwrap();
    let mut controller = configuration_controller(root.path());
    controller.set_game_input_override("game", true).unwrap();
    controller
        .set_game_gamepad_binding("game", "south", "enter")
        .unwrap();
    let woken = launch_fixture(&mut controller);
    if !matches!(leave, Leave::Opening) {
        pump_until(&mut controller, &woken, |controller| {
            controller
                .active
                .as_ref()
                .is_some_and(|active| active.opened)
        });
        assert_eq!(
            controller.input_mapping().gamepad[&GamepadInput::South],
            "enter"
        );
        assert_eq!(
            controller
                .set_game_config("game", "launch_mode", "title")
                .unwrap_err(),
            "SHINKI_EMU_FAMILY_SESSION_ALREADY_ACTIVE"
        );
    }
    controller.leave_game().unwrap();
    assert!(controller.active.as_ref().unwrap().closing.is_some());
    assert_configurable(&mut controller, "space");
    assert_eq!(
        controller.launch("game").unwrap_err(),
        "SHINKI_EMU_SESSION_CLOSING"
    );
    assert_eq!(
        controller.refresh_library().unwrap_err(),
        "SHINKI_EMU_SESSION_CLOSING"
    );
    pump_until(&mut controller, &woken, |controller| {
        controller.active.is_none()
    });
    assert_configurable(&mut controller, "enter");
}

#[test]
fn configuration_is_editable_while_a_game_left_from_the_menu_closes() {
    configuration_follows_leaving(Leave::Menu);
}

#[test]
fn configuration_is_editable_while_a_cancelled_opening_closes() {
    configuration_follows_leaving(Leave::Opening);
}

#[test]
fn a_close_coalesced_with_a_failed_play_record_still_ends_the_session() {
    let root = tempfile::tempdir().unwrap();
    let mut controller = configuration_controller(root.path());
    controller.library.start_play_session("game", 1).unwrap();
    let woken = launch_fixture(&mut controller);
    let epoch = controller.active.as_ref().unwrap().epoch;
    controller.leave_game().unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while !controller.registry.closed_unconsumed(epoch) {
        assert!(Instant::now() < deadline, "owner did not close");
        let _ = woken.recv_timeout(Duration::from_millis(8));
    }
    assert!(controller.advance_runtime().is_err());
    assert!(controller.active.is_none());
    assert!(controller.runtime_deadline().is_none());
    controller.ensure_owner_idle().unwrap();
}
