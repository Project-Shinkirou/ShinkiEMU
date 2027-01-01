mod common;

use shinki_emu_manager_ui_slint::{
    App, Browser, Choice, CompatInfo, Library, ManagerViewModel, SelectedGame, Selection,
    SlintManagerAdapter,
};
use slint::{
    ComponentHandle, LogicalPosition, ModelRc,
    platform::WindowEvent,
    private_unstable_api::re_exports::AccessibleStringProperty,
};

#[test]
fn detail_panel_and_browser_actions_scroll_long_content() {
    let surface = common::SoftwarePlatform::install(false);
    let adapter = SlintManagerAdapter::new().unwrap();
    let mut model = ManagerViewModel::default();
    model.app.appearance.reduce_motion = true;
    adapter.apply(&model);
    let window = adapter.window();
    window.show().unwrap();
    surface.dispatch_event(WindowEvent::WindowActiveChanged(true));
    common::resize(&surface, 1280, 800, false);

    let selection = window.global::<Selection>();
    selection.set_game(SelectedGame {
        id: "g1".into(),
        title: "Long Description Test Game".into(),
        folder_name: "LongDescGame".into(),
        engine: "TestEngine".into(),
        launchable: true,
        description: "这是一段非常非常长的游戏简介用于测试详情面板滚动行为。"
            .repeat(80)
            .into(),
        ..Default::default()
    });
    selection.set_compat(CompatInfo {
        status: "playable".into(),
        notes: "这是一段非常非常长的兼容性说明用于测试详情面板兼容性标签滚动行为。"
            .repeat(60)
            .into(),
        hint: "这是一段非常非常长的兼容性提示用于测试详情面板兼容性标签滚动行为。"
            .repeat(40)
            .into(),
        report_url: "https://example.com/report".into(),
        ..Default::default()
    });
    selection.set_other_versions(ModelRc::from(
        [
            Choice {
                id: "g2".into(),
                label: "另一个版本（初回限定版）".into(),
            },
            Choice {
                id: "g3".into(),
                label: "另一个版本（通常版）".into(),
            },
        ]
        .as_slice(),
    ));
    let library = window.global::<Library>();
    library.set_selected_id("g1".into());
    library.set_detail_open(true);

    let draw = |w, h| common::render_rgb(&surface, w, h, false);
    draw(1280, 800);

    let find_label = |needle: &str| {
        common::all_items(&surface).into_iter().find(|item| {
            item.accessible_string_property(AccessibleStringProperty::Label)
                .is_some_and(|l| l.as_str().contains(needle))
        })
    };

    // Overview tab: long description must scroll down to "同一作品的其他版本".
    let before = find_label("初回限定版").expect("other version item exists");
    let before_y = before.map_to_native_window(before.geometry().origin).y;
    assert!(
        before_y >= 800.0,
        "expected other version item to start below viewport: y={before_y}"
    );
    for _ in 0..10 {
        surface.dispatch_event(WindowEvent::PointerScrolled {
            position: LogicalPosition::new(1080.0, 500.0),
            delta_x: 0.0,
            delta_y: -200.0,
        });
        draw(1280, 800);
    }
    let after = find_label("初回限定版").expect("other version item exists after scroll");
    let after_y = after.map_to_native_window(after.geometry().origin).y;
    assert!(
        after_y < before_y && (0.0..800.0).contains(&after_y),
        "overview did not scroll to other version: before_y={before_y}, after_y={after_y}"
    );

    // Compatibility tab: long notes/hint must scroll down to "报告兼容性".
    // Switch via accessible action since the tab bar is scrolled above the viewport.
    common::invoke_label(&surface, "兼容性");
    for _ in 0..10 {
        surface.dispatch_event(WindowEvent::PointerScrolled {
            position: LogicalPosition::new(1080.0, 500.0),
            delta_x: 0.0,
            delta_y: 200.0,
        });
        draw(1280, 800);
    }
    let report_before = find_label("报告兼容性").expect("report button exists");
    let report_before_y = report_before
        .map_to_native_window(report_before.geometry().origin)
        .y;
    assert!(
        report_before_y >= 800.0,
        "expected report button to start below viewport: y={report_before_y}"
    );
    for _ in 0..15 {
        surface.dispatch_event(WindowEvent::PointerScrolled {
            position: LogicalPosition::new(1080.0, 500.0),
            delta_x: 0.0,
            delta_y: -200.0,
        });
        draw(1280, 800);
    }
    let report_after = find_label("报告兼容性").expect("report button exists after scroll");
    let report_after_y = report_after
        .map_to_native_window(report_after.geometry().origin)
        .y;
    assert!(
        report_after_y < report_before_y && (0.0..800.0).contains(&report_after_y),
        "compat tab did not scroll to report button: before_y={report_before_y}, after_y={report_after_y}"
    );

    // Browser actions popup on a short viewport must scroll down to "转换导出".
    common::resize(&surface, 390, 260, false);
    let browser = window.global::<Browser>();
    browser.set_available(true);
    window.global::<App>().set_page("browser".into());
    browser.set_pane("actions".into());
    draw(390, 260);
    let export_before = find_label("转换导出").expect("export button exists");
    let export_before_y = export_before
        .map_to_native_window(export_before.geometry().origin)
        .y;
    assert!(
        export_before_y >= 260.0,
        "expected export button to start below short viewport: y={export_before_y}"
    );
    for _ in 0..6 {
        surface.dispatch_event(WindowEvent::PointerScrolled {
            position: LogicalPosition::new(260.0, 130.0),
            delta_x: 0.0,
            delta_y: -120.0,
        });
        draw(390, 260);
    }
    let export_after = find_label("转换导出").expect("export button exists after scroll");
    let export_after_y = export_after
        .map_to_native_window(export_after.geometry().origin)
        .y;
    assert!(
        export_after_y < export_before_y && (0.0..260.0).contains(&export_after_y),
        "browser actions did not scroll to export button: before_y={export_before_y}, after_y={export_after_y}"
    );
}
