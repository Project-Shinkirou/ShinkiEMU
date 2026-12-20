mod common;

use std::{cell::Cell, rc::Rc};

use shinki_emu_manager_ui_slint::{
    App, CoreViewModel, Cores, ManagerViewModel, Session, SlintManagerAdapter, i18n,
};
use slint::{ComponentHandle, platform::Key};

#[test]
fn core_selection_and_session_exit_require_explicit_actions() {
    use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
    let surface = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    let (clock, _) = common::SoftwarePlatform::install_with(surface.clone(), None, false);
    i18n::apply("zh-CN");
    let adapter = SlintManagerAdapter::new().unwrap();
    let window = adapter.window();
    let mut model = ManagerViewModel::default();
    model.cores.local_install = true;
    model.library.games = ["first", "second"]
        .into_iter()
        .map(|id| shinki_emu_manager_ui_slint::GameCardViewModel {
            id: id.into(),
            title: id.into(),
            ready: true,
            ..Default::default()
        })
        .collect();
    model.library.total_count = 2;
    model.filters.can_restore = true;
    model.library.prepare_state = "ready".into();
    model.app.appearance.reduce_motion = true;
    model.app.appearance.language = "zh-CN".into();
    for id in ["Alpha", "Beta"] {
        model.cores.items.push(CoreViewModel {
            id: id.into(),
            name: id.into(),
            stem: id.into(),
            state: "installed".into(),
            removable: true,
            version: format!("version-{id}"),
            ..Default::default()
        });
    }
    adapter.apply(&model);
    window.show().unwrap();
    surface.dispatch_event(slint::platform::WindowEvent::WindowActiveChanged(true));
    window.global::<App>().set_page("cores".into());
    let cores = window.global::<Cores>();
    let removed = Rc::new(Cell::new(false));
    let observed = removed.clone();
    cores.on_uninstall(move |stem| {
        assert_eq!(stem.as_str(), "Beta");
        observed.set(true);
    });
    let draw = || common::render_rgb(&surface, 1280, 800, false);
    common::resize(&surface, 1280, 800, false);
    draw();
    for id in ["Alpha", "Beta"] {
        common::click_label(&surface, id);
        draw();
        assert!(cores.get_detail_open());
        assert!(common::has_label_containing(
            &surface,
            &format!("version-{id}")
        ));
    }
    common::click_label(&surface, "维护");
    draw();
    common::click_label(&surface, "卸载");
    draw();
    assert!(!removed.get());
    common::click_label(&surface, "取消");
    draw();
    assert!(!removed.get());
    for _ in 0..2 {
        common::click_label(&surface, "卸载");
        draw();
    }
    assert!(removed.get());
    common::press_key(&surface, Key::Escape);
    draw();
    assert!(!cores.get_detail_open());

    let app = window.global::<App>();
    app.set_page("library-search".into());
    draw();
    cores.invoke_open_for_engine("example".into());
    draw();
    assert_eq!(app.get_page().as_str(), "cores");
    assert_eq!(cores.get_engine_filter().as_str(), "example");
    common::press_key(&surface, Key::Escape);
    draw();
    assert_eq!(app.get_page().as_str(), "library-search");
    assert!(cores.get_return_page().is_empty());

    let launched = Rc::new(Cell::new(false));
    let observed = launched.clone();
    window
        .global::<shinki_emu_manager_ui_slint::Library>()
        .on_launch(move |id| {
            assert_eq!(id.as_str(), "second");
            observed.set(true);
        });
    app.set_page("library".into());
    draw();
    for key in [Key::RightArrow, Key::RightArrow, Key::Return] {
        common::press_key(&surface, key);
        draw();
    }
    assert!(launched.get());

    let restored = Rc::new(Cell::new(false));
    let observed = restored.clone();
    window
        .global::<shinki_emu_manager_ui_slint::Filters>()
        .on_restore(move || observed.set(true));
    app.set_page("filters".into());
    draw();
    common::click_label(&surface, "恢复上一版滤镜");
    assert!(restored.get());

    let session = window.global::<Session>();
    let left = Rc::new(Cell::new(false));
    let observed = left.clone();
    session.on_leave(move || observed.set(true));
    session.set_active(true);
    session.set_phase("running".into());
    session.set_menu_page("main".into());
    session.set_menu_open(true);
    draw();
    common::click_label(&surface, "结束游戏并返回");
    draw();
    assert!(!left.get());
    assert_eq!(session.get_menu_page().as_str(), "leave");
    clock.set(std::time::Duration::from_millis(16));
    draw();
    common::press_key(&surface, Key::Return);
    draw();
    assert!(!session.get_menu_open());
    assert!(!left.get());
    let mobile = || common::render_rgb(&surface, 390, 844, false);
    common::resize(&surface, 390, 844, false);
    window
        .global::<shinki_emu_manager_ui_slint::MaterialWindowAdapter>()
        .set_touch(true);
    let back = Rc::new(Cell::new(0));
    let observed = back.clone();
    session.set_native_touch(true);
    session.set_prefer_touch(true);
    assert!(!session.get_pad_visible());
    session.set_toggle_pad(true);
    assert!(session.get_pad_visible());
    session.set_handles_back(true);
    session.on_input(move |control, down, _| {
        if down && control == "navigation.back" {
            observed.set(observed.get() + 1);
        }
    });
    mobile();
    common::press_key(&surface, Key::Back);
    mobile();
    assert_eq!(back.get(), 1);
    assert!(!session.get_menu_open());
    session.set_handles_back(false);
    session.set_native_touch(false);
    session.set_prefer_touch(false);
    session.set_toggle_pad(false);
    let inputs = Rc::new(Cell::new(0));
    let presses = inputs.clone();
    session.on_input(move |_, down, _| {
        if down {
            presses.set(presses.get() + 1);
        }
    });
    session.set_output_aspect(390.0 / 844.0);
    session.set_raster_width(390.);
    session.set_raster_height(844.);
    session.set_content_width(390.);
    session.set_content_height(844.);
    mobile();
    common::click_label(&surface, "打开游戏菜单");
    mobile();
    assert!(session.get_menu_open());
    assert_eq!(inputs.get(), 0);
    common::click_label(&surface, "画面滤镜");
    mobile();
    assert_eq!(session.get_menu_page().as_str(), "filters");
    common::press_key(&surface, Key::Escape);
    mobile();
    assert_eq!(session.get_menu_page().as_str(), "main");
    common::click_label(&surface, "结束游戏并返回");
    mobile();
    assert!(!left.get());
    common::click_label(&surface, "结束游戏并返回");
    assert!(left.get());
}
