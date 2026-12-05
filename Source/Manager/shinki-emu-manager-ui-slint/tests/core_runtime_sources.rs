//! Focused UI tests for generic core runtime surfaces:
//! - Core -> Sources management (add, toggle, remove, refresh, error)
//! - Origin display for online & installed cores, unavailable/mixed packages
//! - Inline native privileges note & single explicit replacement consent dialog
//! - Bundled-only mobile vs `no-core-download` capability gating
//! - Unknown game manual core selector absence

use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
    time::Duration,
};

use i_slint_core::accessibility::{AccessibilityAction, SupportedAccessibilityAction};
use shinki_emu_manager_ui_slint::{
    App, ChoiceViewModel, CoreReplacementViewModel, CoreSourceViewModel, CoreViewModel, Cores,
    GameCardViewModel, GameSettingsViewModel, Library, ManagerViewModel, MaterialWindowAdapter,
    SelectedGameViewModel, SlintManagerAdapter, i18n, tr,
};
use slint::{
    ComponentHandle, LogicalPosition, SharedString,
    platform::{
        Platform, PointerEventButton, WindowAdapter, WindowEvent,
        software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
    },
    private_unstable_api::re_exports::{AccessibleStringProperty, ItemRc, Key, WindowInner},
};

struct SoftwarePlatform(Rc<MinimalSoftwareWindow>);

impl Platform for SoftwarePlatform {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(self.0.clone())
    }
}

fn render(software: &MinimalSoftwareWindow, width: u32, height: u32) -> Vec<u8> {
    software.set_size(slint::PhysicalSize::new(width, height));
    software.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: 1.0 });
    software.dispatch_event(WindowEvent::Resized {
        size: slint::LogicalSize::new(width as f32, height as f32),
    });
    let mut pixels = vec![slint::Rgb8Pixel { r: 0, g: 0, b: 0 }; width as usize * height as usize];
    for frame in 0..24 {
        slint::platform::update_timers_and_animations();
        software.request_redraw();
        software.draw_if_needed(|renderer| {
            renderer.render(&mut pixels, width as usize);
        });
        if frame >= 4 && !software.window().has_active_animations() {
            break;
        }
        std::thread::sleep(Duration::from_millis(4));
    }
    pixels.iter().flat_map(|p| [p.r, p.g, p.b, 255]).collect()
}

fn all_items(software: &MinimalSoftwareWindow) -> Vec<ItemRc> {
    let window = WindowInner::from_pub(software.window());
    let mut stack = vec![window.window_item_rc().expect("window item")];
    stack.extend(
        window
            .active_popups()
            .iter()
            .map(|popup| ItemRc::new_root(popup.component.clone())),
    );
    let mut found = Vec::new();
    while let Some(item) = stack.pop() {
        stack.extend(std::iter::successors(
            item.first_child(),
            ItemRc::next_sibling,
        ));
        found.push(item);
    }
    found
}

fn matching_label(
    software: &MinimalSoftwareWindow,
    mut pred: impl FnMut(&str, &ItemRc) -> bool,
) -> Option<ItemRc> {
    all_items(software).into_iter().find(|item| {
        item.accessible_string_property(AccessibleStringProperty::Label)
            .is_some_and(|label| pred(label.as_str(), item))
    })
}

fn has_label(software: &MinimalSoftwareWindow, expected: &str) -> bool {
    matching_label(software, |label, _| label == expected).is_some()
}

fn has_label_containing(software: &MinimalSoftwareWindow, needle: &str) -> bool {
    matching_label(software, |label, _| label.contains(needle)).is_some()
}

fn has_description_containing(software: &MinimalSoftwareWindow, needle: &str) -> bool {
    all_items(software).into_iter().any(|item| {
        item.accessible_string_property(AccessibleStringProperty::Description)
            .is_some_and(|desc| desc.as_str().contains(needle))
    })
}

fn invoke_label(software: &MinimalSoftwareWindow, expected: &str) {
    let item = matching_label(software, |label, item| {
        label == expected
            && item
                .supported_accessibility_actions()
                .contains(SupportedAccessibilityAction::Default)
    })
    .unwrap_or_else(|| panic!("actionable item not found: {expected}"));
    item.accessible_action(&AccessibilityAction::Default);
}

fn click_item(software: &MinimalSoftwareWindow, item: &ItemRc) {
    let center = item.map_to_native_window(item.geometry().center());
    let pos = LogicalPosition::new(center.x, center.y);
    software.dispatch_event(WindowEvent::PointerMoved { position: pos });
    software.dispatch_event(WindowEvent::PointerPressed {
        position: pos,
        button: PointerEventButton::Left,
    });
    software.dispatch_event(WindowEvent::PointerReleased {
        position: pos,
        button: PointerEventButton::Left,
    });
}

fn click_label(software: &MinimalSoftwareWindow, expected: &str) {
    let item = matching_label(software, |label, _| label == expected)
        .unwrap_or_else(|| panic!("clickable item not found: {expected}"));
    click_item(software, &item);
}

fn press_key(software: &MinimalSoftwareWindow, key: Key) {
    let text: SharedString = key.into();
    software.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    software.dispatch_event(WindowEvent::KeyReleased { text });
}

fn type_text(software: &MinimalSoftwareWindow, text: &str) {
    for ch in text.chars() {
        let s: SharedString = ch.to_string().into();
        software.dispatch_event(WindowEvent::KeyPressed { text: s.clone() });
        software.dispatch_event(WindowEvent::KeyReleased { text: s });
    }
}

fn save_png(dir: &Option<PathBuf>, name: &str, width: u32, height: u32, rgba: Vec<u8>) {
    let Some(dir) = dir else { return };
    std::fs::create_dir_all(dir).expect("create screenshot dir");
    image::RgbaImage::from_raw(width, height, rgba)
        .expect("rgba dimensions")
        .save(dir.join(format!("{name}-{width}x{height}.png")))
        .expect("write png");
}

fn base_desktop_model() -> ManagerViewModel {
    let mut m = ManagerViewModel::default();
    m.app.appearance.theme_mode = "dark".into();
    m.app.appearance.reduce_motion = true;
    m.library.prepare_state = "ready".into();
    m.cores.online_downloads = true;
    m.cores.local_install = true;
    m.cores.engines = vec![
        ChoiceViewModel {
            id: "fvp".into(),
            label: "FVP".into(),
        },
        ChoiceViewModel {
            id: "krkr".into(),
            label: "KiriKiri".into(),
        },
    ];
    m
}

#[test]
fn runtime_sources_origins_replacement_mobile_and_unknown_game_ui() {
    let software = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(SoftwarePlatform(software.clone()))).unwrap();
    i18n::apply("zh-CN");

    let adapter = SlintManagerAdapter::new().unwrap();
    let window = adapter.window();
    let cores = window.global::<Cores>();
    let app = window.global::<App>();
    let library = window.global::<Library>();
    let shot_dir = std::env::var_os("SHINKI_UI_SCREENSHOT_DIR").map(PathBuf::from);
    window.show().unwrap();

    // ------------------------------------------------------------------
    // 1. Origins (online + installed + local mixed + unavailable) & note
    // ------------------------------------------------------------------
    const SOURCE_A: &str = "https://alpha.example.org/shinki/v2/";
    const SOURCE_B: &str = "https://beta.example.org/cores/";

    let mut m = base_desktop_model();
    m.cores.sources = vec![
        CoreSourceViewModel {
            id: "official".into(),
            name: "ShinkiEMU 官方源".into(),
            url: "https://project-shinkirou.github.io/data/shinkiemu/v2/".into(),
            official: true,
            enabled: true,
            status: "ready".into(),
            last_synced: "2026-12-05 10:00".into(),
            core_count: 17,
            error: String::new(),
        },
        CoreSourceViewModel {
            id: SOURCE_A.into(),
            name: "Alpha Mirror".into(),
            url: SOURCE_A.into(),
            official: false,
            enabled: true,
            status: "ready".into(),
            last_synced: "2026-12-05 10:02".into(),
            core_count: 3,
            error: String::new(),
        },
        CoreSourceViewModel {
            id: SOURCE_B.into(),
            name: "Beta Community".into(),
            url: SOURCE_B.into(),
            official: false,
            enabled: true,
            status: "error".into(),
            last_synced: "2026-12-04 18:00".into(),
            core_count: 2,
            error: "HTTP 503 Service Unavailable".into(),
        },
    ];
    m.cores.items = vec![
        CoreViewModel {
            id: "demo.fvp".into(),
            stem: "demo.fvp".into(),
            name: "Demo FVP".into(),
            engine_id: "fvp".into(),
            engine_ids: vec!["fvp".into()],
            engine: "FVP".into(),
            version: "1.0.0".into(),
            state: "installed".into(),
            source: "third-party".into(),
            origin_kind: "third-party".into(),
            origin_id: SOURCE_A.into(),
            origin_label: "Alpha Mirror".into(),
            removable: true,
            ..Default::default()
        },
        CoreViewModel {
            id: "demo.fvp".into(),
            stem: String::new(),
            name: "Demo FVP (Beta)".into(),
            engine_id: "fvp".into(),
            engine_ids: vec!["fvp".into(), "krkr".into()],
            engine: "FVP · KiriKiri".into(),
            version: "2.0.0".into(),
            state: "available".into(),
            source: "third-party".into(),
            origin_kind: "third-party".into(),
            origin_id: SOURCE_B.into(),
            origin_label: "Beta Community".into(),
            replace_action: true,
            ..Default::default()
        },
        CoreViewModel {
            id: "local.mixed".into(),
            stem: "local.mixed".into(),
            name: "Mixed Local Core".into(),
            engine_id: "krkr".into(),
            engine_ids: vec!["krkr".into(), "fvp".into()],
            engine: "KiriKiri · FVP".into(),
            version: "0.3.0".into(),
            state: "installed".into(),
            source: "local".into(),
            origin_kind: "local".into(),
            implementations: vec![
                ChoiceViewModel {
                    id: "local.mixed.krkr".into(),
                    label: "KiriKiri (local.mixed.krkr)".into(),
                },
                ChoiceViewModel {
                    id: "local.mixed.fvp".into(),
                    label: "FVP (local.mixed.fvp)".into(),
                },
            ],
            ignored_families: vec!["future_eng".into()],
            removable: true,
            ..Default::default()
        },
        CoreViewModel {
            id: "legacy.v1".into(),
            stem: "legacy.v1".into(),
            name: "Legacy v1 Core".into(),
            engine_id: String::new(),
            engine: String::new(),
            version: "0.1.0".into(),
            state: "unavailable".into(),
            source: "local".into(),
            origin_kind: "local".into(),
            message: "旧版 v1 核心包不可运行，可安全移除。".into(),
            removable: true,
            ..Default::default()
        },
    ];
    adapter.apply(&m);
    app.set_page("cores".into());
    let frame_list = render(&software, 1280, 800);
    save_png(&shot_dir, "cores-list-origins", 1280, 800, frame_list);

    // Inline native privileges note is visible.
    assert!(
        has_label(
            &software,
            tr!("核心以原生代码运行，不提供沙箱隔离。请仅安装来自可信来源的核心包。")
        ),
        "inline native privileges note must be visible"
    );
    // Row subtitles show origin for installed and online entries.
    assert!(has_description_containing(&software, "Alpha Mirror"));
    assert!(has_description_containing(&software, "Beta Community"));
    assert!(has_description_containing(&software, tr!("本地导入")));

    // Per-card, source-aware engine_ids filtering: same package ID "demo.fvp" has
    // ["fvp"] on SOURCE_A and ["fvp", "krkr"] on SOURCE_B; filtering by "krkr"
    // shows only SOURCE_B's card (and Mixed Local Core), not SOURCE_A's card.
    cores.set_engine_filter("krkr".into());
    render(&software, 1280, 800);
    assert!(has_label(&software, "Demo FVP (Beta)"));
    assert!(has_label(&software, "Mixed Local Core"));
    assert!(!has_label(&software, "Demo FVP"));
    cores.set_engine_filter("".into());
    render(&software, 1280, 800);

    // Open same-ID Beta entry -> must match Beta (origin SOURCE_B), show "替换…",
    // and emit exact (package_id, origin_id).
    let online_calls: Rc<RefCell<Vec<(String, String)>>> = Rc::new(RefCell::new(Vec::new()));
    let calls_ref = online_calls.clone();
    cores.on_install_online(move |pkg, origin| {
        calls_ref.borrow_mut().push((pkg.into(), origin.into()));
    });

    invoke_label(&software, "Demo FVP (Beta)");
    let frame_detail = render(&software, 1280, 800);
    save_png(
        &shot_dir,
        "cores-detail-origin-replace",
        1280,
        800,
        frame_detail,
    );
    assert!(cores.get_detail_open());
    assert!(has_label_containing(&software, SOURCE_B));
    assert!(has_label(&software, tr!("替换…")));
    click_label(&software, tr!("替换…"));
    assert_eq!(
        online_calls.borrow().as_slice(),
        &[("demo.fvp".to_string(), SOURCE_B.to_string())]
    );
    press_key(&software, Key::Escape);
    render(&software, 1280, 800);
    assert!(!cores.get_detail_open());

    // Open Mixed Local Core -> ignored unknown engine family is listed and
    // multi-implementation selector dispatches the chosen logical plugin_id.
    let diagnosed: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
    let d_ref = diagnosed.clone();
    cores.on_diagnose(move |id| d_ref.borrow_mut().push(id.into()));
    invoke_label(&software, "Mixed Local Core");
    render(&software, 1280, 800);
    assert!(has_label(&software, "future_eng"));
    assert!(has_label(&software, tr!("逻辑核心")));
    click_label(&software, tr!("诊断"));
    assert_eq!(
        diagnosed.borrow().as_slice(),
        &["local.mixed.krkr".to_string()]
    );
    click_label(&software, tr!("逻辑核心"));
    render(&software, 1280, 800);
    invoke_label(&software, "FVP (local.mixed.fvp)");
    render(&software, 1280, 800);
    click_label(&software, tr!("诊断"));
    assert_eq!(
        diagnosed.borrow().as_slice(),
        &[
            "local.mixed.krkr".to_string(),
            "local.mixed.fvp".to_string()
        ]
    );
    press_key(&software, Key::Escape);
    render(&software, 1280, 800);
    // Open Legacy v1 Core (unavailable) -> shows 不可用 and 移除, never 诊断 or 默认设置.
    let uninstalled: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
    let u_ref = uninstalled.clone();
    cores.on_uninstall(move |stem| u_ref.borrow_mut().push(stem.into()));
    invoke_label(&software, "Legacy v1 Core");
    let frame_unavail = render(&software, 1280, 800);
    save_png(
        &shot_dir,
        "cores-detail-unavailable",
        1280,
        800,
        frame_unavail,
    );
    assert!(has_label(&software, tr!("不可用")));
    assert!(has_label(&software, tr!("移除")));
    assert!(!has_label(&software, tr!("诊断")));
    assert!(!has_label(&software, tr!("默认设置")));
    click_label(&software, tr!("移除"));
    assert_eq!(uninstalled.borrow().as_slice(), &["legacy.v1".to_string()]);
    press_key(&software, Key::Escape);
    render(&software, 1280, 800);

    // ------------------------------------------------------------------
    // 2. Core -> Sources management (add / toggle / remove / refresh)
    // ------------------------------------------------------------------
    let added: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
    let toggled: Rc<RefCell<Vec<(String, bool)>>> = Rc::new(RefCell::new(Vec::new()));
    let removed: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
    let refreshed = Rc::new(Cell::new(0u32));

    let a_ref = added.clone();
    cores.on_add_source(move |url| a_ref.borrow_mut().push(url.into()));
    let t_ref = toggled.clone();
    cores.on_toggle_source(move |id, enabled| t_ref.borrow_mut().push((id.into(), enabled)));
    let r_ref = removed.clone();
    cores.on_remove_source(move |id| r_ref.borrow_mut().push(id.into()));
    let ref_ref = refreshed.clone();
    cores.on_refresh_sources(move || ref_ref.set(ref_ref.get() + 1));

    click_label(&software, tr!("软件源"));
    let frame_sources = render(&software, 1280, 800);
    save_png(&shot_dir, "cores-sources-desktop", 1280, 800, frame_sources);
    let frame_sources_mobile = render(&software, 360, 780);
    save_png(
        &shot_dir,
        "cores-sources-mobile",
        360,
        780,
        frame_sources_mobile,
    );
    render(&software, 1280, 800);
    assert!(cores.get_sources_open());

    // Official source cannot be removed; third-party sources can.
    assert!(has_label(&software, "ShinkiEMU 官方源"));
    assert!(!has_label(&software, "移除 ShinkiEMU 官方源"));
    assert!(has_label(&software, "移除 Alpha Mirror"));
    assert!(has_label(&software, "HTTP 503 Service Unavailable"));

    // Toggle official & third-party preserving exact IDs.
    click_label(&software, "启用软件源 ShinkiEMU 官方源");
    click_label(&software, "启用软件源 Alpha Mirror");
    assert_eq!(
        toggled.borrow().as_slice(),
        &[
            ("official".to_string(), false),
            (SOURCE_A.to_string(), false),
        ]
    );

    // Remove third-party preserving exact ID.
    click_label(&software, "移除 Alpha Mirror");
    assert_eq!(removed.borrow().as_slice(), &[SOURCE_A.to_string()]);

    // Refresh sources.
    click_label(&software, tr!("刷新"));
    assert_eq!(refreshed.get(), 1);

    // Add third-party HTTPS URL directly (add = consent, no confirm popup).
    click_label(&software, tr!("HTTPS 目录根地址"));
    type_text(&software, "https://gamma.example/repo/");
    render(&software, 1280, 800);
    click_label(&software, tr!("添加"));
    assert_eq!(
        added.borrow().as_slice(),
        &["https://gamma.example/repo/".to_string()]
    );

    // Error feedback renders inline; incrementing source_added clears input.
    m.cores.source_error = "仅支持 HTTPS 目录根地址。".into();
    adapter.apply(&m);
    render(&software, 1280, 800);
    assert!(has_label(&software, "仅支持 HTTPS 目录根地址。"));
    m.cores.source_error.clear();
    m.cores.source_added += 1;
    adapter.apply(&m);
    render(&software, 1280, 800);
    assert!(!has_label(&software, "仅支持 HTTPS 目录根地址。"));

    press_key(&software, Key::Escape);
    render(&software, 1280, 800);
    assert!(!cores.get_sources_open());

    // ------------------------------------------------------------------
    // 3. Single explicit replacement consent dialog
    // ------------------------------------------------------------------
    let confirmed = Rc::new(Cell::new(0u32));
    let cancelled = Rc::new(Cell::new(0u32));
    let cf_ref = confirmed.clone();
    cores.on_confirm_replacement(move || cf_ref.set(cf_ref.get() + 1));
    let cn_ref = cancelled.clone();
    cores.on_cancel_replacement(move || cn_ref.set(cn_ref.get() + 1));

    m.cores.pending_replacement = CoreReplacementViewModel {
        package_id: "demo.fvp".into(),
        display_name: "Demo FVP".into(),
        current_origin: "Alpha Mirror".into(),
        current_origin_url: SOURCE_A.into(),
        current_version: "1.0.0".into(),
        incoming_origin: "Beta Community".into(),
        incoming_origin_url: SOURCE_B.into(),
        incoming_version: "2.0.0".into(),
        note: "更新绑定将改为 Beta Community。".into(),
    };
    adapter.apply(&m);
    let frame_replace = render(&software, 1280, 800);
    save_png(
        &shot_dir,
        "cores-replacement-dialog",
        1280,
        800,
        frame_replace,
    );
    let frame_replace_mobile = render(&software, 360, 780);
    save_png(
        &shot_dir,
        "cores-replacement-dialog-mobile",
        360,
        780,
        frame_replace_mobile,
    );
    render(&software, 1280, 800);

    assert!(has_label(&software, "Demo FVP"));
    assert!(has_label(&software, "Alpha Mirror · 1.0.0"));
    assert!(has_label(&software, "Beta Community · 2.0.0"));

    click_label(&software, tr!("取消"));
    assert_eq!(cancelled.get(), 1);
    press_key(&software, Key::Escape);
    assert_eq!(cancelled.get(), 2);
    click_label(&software, tr!("替换"));
    assert_eq!(confirmed.get(), 1);

    m.cores.pending_replacement = CoreReplacementViewModel::default();
    adapter.apply(&m);
    render(&software, 1280, 800);

    // ------------------------------------------------------------------
    // 4. `no-core-download` vs bundled-only mobile
    // ------------------------------------------------------------------
    m.cores.online_downloads = false;
    m.cores.local_install = true;
    adapter.apply(&m);
    render(&software, 1280, 800);
    assert!(!has_label(&software, tr!("软件源")));
    assert!(has_label(&software, tr!("从本地安装…")));
    assert!(has_label(
        &software,
        tr!("核心以原生代码运行，不提供沙箱隔离。请仅安装来自可信来源的核心包。")
    ));
    assert!(!has_label(&software, "Demo FVP (Beta)"));

    // Bundled-only mobile (iOS / OHOS): no local install, no network, only bundled rows.
    let mut mobile = ManagerViewModel::default();
    mobile.app.appearance.theme_mode = "dark".into();
    mobile.app.appearance.reduce_motion = true;
    mobile.cores.online_downloads = false;
    mobile.cores.local_install = false;
    mobile.cores.items = vec![
        CoreViewModel {
            id: "bundled.fvp".into(),
            name: "Bundled FVP".into(),
            engine_id: "fvp".into(),
            engine: "FVP".into(),
            version: "1.0.0".into(),
            state: "loaded".into(),
            source: "bundled".into(),
            origin_kind: "bundled".into(),
            ..Default::default()
        },
        CoreViewModel {
            id: "local.hidden".into(),
            name: "Local Hidden".into(),
            engine_id: "fvp".into(),
            engine: "FVP".into(),
            state: "installed".into(),
            source: "local".into(),
            origin_kind: "local".into(),
            ..Default::default()
        },
        CoreViewModel {
            id: "online.hidden".into(),
            name: "Online Hidden".into(),
            engine_id: "fvp".into(),
            engine: "FVP".into(),
            state: "available".into(),
            source: "official".into(),
            origin_kind: "official".into(),
            origin_id: "official".into(),
            ..Default::default()
        },
    ];
    window.global::<MaterialWindowAdapter>().set_touch(true);
    adapter.apply(&mobile);
    let frame_mobile_bundled = render(&software, 360, 780);
    save_png(
        &shot_dir,
        "cores-mobile-bundled-only",
        360,
        780,
        frame_mobile_bundled,
    );
    assert!(has_label(&software, "Bundled FVP"));
    assert!(!has_label(&software, "Local Hidden"));
    assert!(!has_label(&software, "Online Hidden"));
    assert!(!has_label(&software, tr!("从本地安装…")));
    assert!(!has_label(&software, tr!("软件源")));
    assert!(!has_label(
        &software,
        tr!("核心以原生代码运行，不提供沙箱隔离。请仅安装来自可信来源的核心包。")
    ));

    // Empty bundled composition (e.g. --bundled-cores none).
    mobile.cores.items.clear();
    adapter.apply(&mobile);
    let frame_mobile_empty = render(&software, 360, 780);
    save_png(
        &shot_dir,
        "cores-mobile-empty-bundle",
        360,
        780,
        frame_mobile_empty,
    );
    assert!(has_label(&software, tr!("此安装包未随附核心。")));
    assert!(!has_label(&software, tr!("从本地安装…")));
    window.global::<MaterialWindowAdapter>().set_touch(false);

    // ------------------------------------------------------------------
    // 5. Unknown game: manual core selector absent by controller capability
    // ------------------------------------------------------------------
    let mut unknown = base_desktop_model();
    unknown.library.selected_id = "g-unknown".into();
    unknown.library.games = vec![GameCardViewModel {
        id: "g-unknown".into(),
        title: "Unknown Title".into(),
        subtitle: "未知引擎".into(),
        ready: false,
        problem: "未能识别游戏引擎".into(),
        ..Default::default()
    }];
    unknown.selection.game = SelectedGameViewModel {
        id: "g-unknown".into(),
        title: "Unknown Title".into(),
        engine: "未知引擎".into(),
        engine_id: String::new(),
        launchable: false,
        missing_core: false,
        problem: "未能识别游戏引擎".into(),
        ..Default::default()
    };
    unknown.selection.emulator_choices.clear();
    unknown.game_settings = GameSettingsViewModel {
        game_id: "g-unknown".into(),
        title: "Unknown Title".into(),
        emulator_choices: Vec::new(),
        configuration_state: "unrecognized".into(),
        ..Default::default()
    };
    adapter.apply(&unknown);
    app.set_page("library".into());
    library.set_detail_open(true);
    let frame_unknown_detail = render(&software, 1280, 800);
    save_png(
        &shot_dir,
        "detail-unknown-game",
        1280,
        800,
        frame_unknown_detail,
    );
    assert!(has_label(&software, tr!("开始游戏")));
    assert!(!has_label(&software, tr!("模拟器")));
    assert!(!has_label(&software, tr!("安装核心")));
    assert!(!has_label(&software, tr!("前往核心")));

    // Cross-family recognized game (empty engine_id until chosen, non-empty emulator_choices)
    // still exposes the controller-supplied selector in detail.
    unknown.selection.emulator_choices = vec![
        ChoiceViewModel {
            id: "demo.fvp".into(),
            label: "Demo FVP".into(),
        },
        ChoiceViewModel {
            id: "demo.artemis".into(),
            label: "Demo Artemis".into(),
        },
    ];
    adapter.apply(&unknown);
    render(&software, 1280, 800);
    assert!(has_label(&software, tr!("模拟器")));

    // Game settings for unrecognized game also omits manual core selector.
    library.set_detail_open(false);
    app.set_page("game-settings".into());
    let frame_unknown_settings = render(&software, 1280, 800);
    save_png(
        &shot_dir,
        "game-settings-unknown-game",
        1280,
        800,
        frame_unknown_settings,
    );
    assert!(!has_label(&software, tr!("模拟器")));
    assert!(!has_label(&software, tr!("前往核心")));

    window.hide().unwrap();
}
