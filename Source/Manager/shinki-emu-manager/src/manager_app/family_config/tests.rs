use super::*;
use shinki_emu_core_host::{ConfigFileFilter, ConfigPathOptions};
use shinki_emu_manager_core::{model::ConfigFlags};

const QLIE: &str = "crysirror-qlie";
const REALLIVE: &str = "crysirror-reallive";

fn nls_field() -> ConfigField {
    ConfigField {
        id: "nls".into(),
        label: "Producer NLS".into(),
        group: "Language".into(),
        kind: ConfigKind::Enum {
            choices: ["auto", "sjis", "gbk", "other"].map(str::to_owned).to_vec(),
        },
        default: ConfigValue::Enum("auto".into()),
        description: "Producer description".into(),
        choice_labels: [
            "Producer automatic",
            "Producer SJIS",
            "Producer GBK",
            "Producer other",
        ]
        .map(str::to_owned)
        .to_vec(),
        flags: ConfigFlags::default(),
        step: None,
        unit: String::new(),
    }
}

fn font_path_field(id: &str, game_relative: bool) -> ConfigField {
    ConfigField {
        id: id.into(),
        label: "Producer font".into(),
        group: "Display".into(),
        kind: ConfigKind::String { max_bytes: 4096 },
        default: ConfigValue::String(String::new()),
        description: String::new(),
        choice_labels: Vec::new(),
        flags: ConfigFlags {
            file_path: true,
            game_relative,
            ..ConfigFlags::default()
        },
        step: None,
        unit: String::new(),
    }
}

fn multi_core_controller() -> (tempfile::TempDir, ShinkiEmuManagerController) {
    let root = tempfile::tempdir().unwrap();
    let mut app = ShinkiEmuManagerController::open_library(
        root.path().into(),
        FrameMailbox::new(),
        Vec::new(),
    )
    .unwrap();
    let implementations = [(QLIE, "qlie"), (REALLIVE, "reallive")];
    app.registry
        .set_test_inventory(recognition::RuntimeInventory::test_package(
            "crysirror",
            &implementations,
        ));
    for (plugin, family) in implementations {
        let mut configuration = vec![nls_field()];
        let mut config_paths = BTreeMap::new();
        if plugin == QLIE {
            configuration.push(font_path_field("font_path", false));
            configuration.push(font_path_field("game_font", true));
            config_paths.insert(
                "font_path".into(),
                ConfigPathOptions {
                    filter: Some(ConfigFileFilter {
                        label: "Fonts".into(),
                        extensions: vec!["ttf".into()],
                    }),
                    validates_path: true,
                },
            );
        }
        app.registry.set_test_metadata(owner::CoreMetadata {
            input: Default::default(),
            descriptor: FamilyPluginDescriptor {
                family_id: family.into(),
                plugin_id: plugin.into(),
                abi_fingerprint: shinki_emu_probe::family::INDEPENDENT_FAMILY_ABI_FINGERPRINT.into(),
                version: "1.0.0".into(),
                capabilities: vec![shinki_emu_probe::family::FamilyCapability::CpuFrame],
                supported_formats: vec!["test".into()],
                display_name: plugin.into(),
                family_name: family.into(),
                render: None,
            },
            configuration,
            menu: Vec::new(),
            config_paths,
            extensions: Vec::new(),
        });
    }
    (root, app)
}

#[test]
fn multi_core_defaults_select_and_store_each_logical_core_independently() {
    let (_root, mut app) = multi_core_controller();
    let model = app.select_emulator_defaults(QLIE).unwrap();
    let card = model
        .cores
        .items
        .iter()
        .find(|item| item.id == "crysirror")
        .unwrap();
    assert_eq!(
        card.implementations
            .iter()
            .map(|item| item.id.as_str())
            .collect::<Vec<_>>(),
        [QLIE, REALLIVE]
    );
    assert_eq!(model.cores.default_plugin, QLIE);
    assert_eq!(model.cores.default_configuration_state, "ready");
    assert!(
        model
            .cores
            .default_fields
            .iter()
            .any(|field| field.key == "font_path")
    );
    app.set_emulator_default(QLIE, "nls", "sjis").unwrap();

    let model = app.select_emulator_defaults(REALLIVE).unwrap();
    assert_eq!(model.cores.default_plugin, REALLIVE);
    assert_eq!(model.cores.default_fields.len(), 1);
    assert_eq!(model.cores.default_fields[0].value, "auto");
    app.set_emulator_default(REALLIVE, "nls", "gbk").unwrap();

    let model = app.select_emulator_defaults(QLIE).unwrap();
    assert_eq!(model.cores.default_fields[0].value, "sjis");
    assert!(model.cores.default_fields[0].overridden);
    let model = app.reset_emulator_default(QLIE, "nls").unwrap();
    assert_eq!(model.cores.default_fields[0].value, "auto");
    assert!(!model.cores.default_fields[0].overridden);
    let model = app.select_emulator_defaults(REALLIVE).unwrap();
    assert_eq!(model.cores.default_fields[0].value, "gbk");
}

#[test]
fn global_path_picking_accepts_absolute_paths_and_requires_a_game_for_relative_fields() {
    let (root, mut app) = multi_core_controller();
    let path = root.path().join("sample.ttf");
    fs::write(&path, []).unwrap();
    let commands = app.registry.test_commands();
    app.select_emulator_defaults(QLIE).unwrap();
    let pick = app.config_path_pick("", "font_path").unwrap();
    assert!(!pick.directory);
    assert_eq!(pick.title, tr!("字体文件"));
    assert_eq!(pick.filter.unwrap().extensions, ["ttf"]);

    app.set_config_path("", "font_path", &path).unwrap();
    let owner::Command::ValidateConfigPath {
        plugin_id,
        field_id,
        path: picked,
        game,
        game_relative,
        reply,
    } = commands.try_recv().unwrap()
    else {
        panic!("expected core path validation");
    };
    assert_eq!(plugin_id, QLIE);
    assert_eq!(field_id, "font_path");
    assert_eq!(picked, path);
    assert!(game.is_none());
    assert!(!game_relative);
    let canonical = canonical_config_path(&picked).unwrap();
    reply
        .send(config_path_value(
            &canonical,
            game.as_deref(),
            game_relative,
        ))
        .unwrap();
    // The validation reply belongs to QLIE even if a different core is shown.
    app.select_emulator_defaults(REALLIVE).unwrap();
    assert!(app.poll_config_path());
    let model = app.select_emulator_defaults(QLIE).unwrap();
    let field = model
        .cores
        .default_fields
        .iter()
        .find(|field| field.key == "font_path")
        .unwrap();
    assert_eq!(field.value, canonical.to_str().unwrap());
    assert!(field.overridden);
    assert!(
        !model
            .cores
            .default_fields
            .iter()
            .any(|field| field.key == "game_font")
    );
    assert!(
        app.config_path_pick("", "game_font")
            .err()
            .unwrap()
            .contains("requires a game")
    );
    assert!(
        app.set_config_path("", "game_font", &path)
            .err()
            .unwrap()
            .contains("requires a game")
    );

    let game_id = "qlie-game";
    app.library
        .add_game(&GameRecord {
            game_id: game_id.into(),
            title: "QLIE test".into(),
            user_title: None,
            location: root.path().to_str().unwrap().into(),
            family_id: Some("qlie".into()),
            content_fingerprint: None,
            added_at_unix_ms: 1,
        })
        .unwrap();
    app.set_recognition(
        game_id,
        vec![shinki_emu_probe::detection::EngineDetection {
            family_id: "qlie".into(),
            format: "fixture".into(),
            declared: None,
        }],
    )
    .unwrap();
    app.install_probe_choice(game_id, QLIE).unwrap();
    app.config_path_pick(game_id, "game_font").unwrap();
    app.set_config_path(game_id, "game_font", &path).unwrap();
    assert_eq!(
        app.library.family_overrides(QLIE, game_id).unwrap(),
        [ConfigEntry {
            id: "game_font".into(),
            value: ConfigValue::String("sample.ttf".into())
        }]
    );
}

#[test]
fn headless_audio_is_private_to_the_runner() {
    let audio = ConfigField {
        id: "headless_audio_device".into(),
        group: "Diagnostics".into(),
        kind: ConfigKind::Enum {
            choices: vec!["native".into(), "nullaudiodevice".into()],
        },
        default: ConfigValue::Enum("native".into()),
        choice_labels: vec![],
        ..nls_field()
    };
    let schema = [audio, nls_field()];
    let saved = [
        ConfigEntry {
            id: schema[0].id.clone(),
            value: ConfigValue::Enum("nullaudiodevice".into()),
        },
        ConfigEntry {
            id: schema[1].id.clone(),
            value: ConfigValue::Enum("gbk".into()),
        },
    ];
    let fields = config_field_views(&schema, &saved, &saved);
    assert_eq!(fields.len(), 1);
    assert_eq!(fields[0].key, "nls");
    assert_eq!(fields[0].value, "gbk");
    assert!(fields[0].overridden);
    let mut session = saved.clone();
    reset_headless_audio(&schema, &mut session);
    assert_eq!(session[0].value, schema[0].default);
    assert_eq!(session[1], saved[1]);
    assert_eq!(saved[0].value, ConfigValue::Enum("nullaudiodevice".into()));
}

#[test]
fn config_labels_translate_known_fields_and_preserve_producer_fallbacks() {
    let known = nls_field();
    let unknown = ConfigField {
        id: "another_nls".into(),
        group: "Producer group".into(),
        ..known.clone()
    };
    let entries = [&known, &unknown].map(|field| ConfigEntry {
        id: field.id.clone(),
        value: ConfigValue::Enum("sjis".into()),
    });
    let views = config_field_views(&[known, unknown], &entries, &[]);
    let [known, unknown] = views.as_slice() else {
        panic!("expected two views")
    };
    assert_eq!(known.label, tr!("文本编码"));
    assert_eq!(known.group, tr!("语言"));
    assert_eq!(known.description, "Producer description");
    assert_eq!(known.display_value, "Producer SJIS");
    assert_eq!(
        known.options,
        [tr!("自动"), "Producer SJIS", "Producer GBK", "Producer other"]
    );
    assert_eq!(known.option_values, ["auto", "sjis", "gbk", "other"]);
    assert_eq!(unknown.label, "Producer NLS");
    assert_eq!(unknown.group, "Producer group");
    assert_eq!(unknown.display_value, "Producer SJIS");
}
