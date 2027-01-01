mod common;

use shinki_emu_manager_ui_slint::{
    App, GameSettings, ManagerViewModel, ReleaseViewModel, Selection, SlintManagerAdapter, i18n,
};
use slint::{
    ComponentHandle,
    platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
};
use std::{cell::RefCell, rc::Rc};

#[test]
fn release_selection_tracks_the_saved_pin() {
    let surface = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    let _platform = common::SoftwarePlatform::install_with(surface.clone(), None, false);
    i18n::apply("zh-CN");
    let adapter = SlintManagerAdapter::new().unwrap();
    let window = adapter.window();
    let mut model = ManagerViewModel::default();
    model.app.appearance.language = "zh-CN".into();
    model.app.appearance.reduce_motion = true;
    model.game_settings.game_id = "example".into();
    model.selection.game.id = model.game_settings.game_id.clone();
    model.selection.vndb_id = "v1".into();
    model.selection.releases = ["r1", "r2"]
        .into_iter()
        .map(|id| ReleaseViewModel {
            release_id: id.into(),
            title: "Same title".into(),
            ..Default::default()
        })
        .collect();
    model.selection.releases[0].steam_app_ids = vec![324160];
    model.selection.releases[0].steam_match = true;
    model.selection.releases[0].languages = vec!["zh-Hans".into(), "en".into()];
    model.selection.releases[0].official = Some(true);
    model.selection.releases[0].patch = Some(false);
    model.selection.releases[1].official = Some(true);
    model.selection.releases[1].patch = Some(true);
    adapter.apply(&model);
    window.show().unwrap();
    window.global::<App>().set_page("game-settings".into());
    window
        .global::<GameSettings>()
        .set_section("metadata".into());
    let requests = Rc::new(RefCell::new(Vec::new()));
    let log = requests.clone();
    window
        .global::<Selection>()
        .on_pin_release(move |id| log.borrow_mut().push(id.to_string()));
    common::resize(&surface, 1280, 1120, false);
    let draw = || common::render_rgb(&surface, 1280, 1120, false);
    let click = |id: &str| {
        let row = common::matching_label(&surface, |label, _| {
            label.contains("Same title") && label.contains(id)
        })
        .unwrap();
        common::click_item(&surface, &row);
    };
    draw();
    for label in ["Steam 324160", "简体中文", "官方 · 本体", "官方 · 补丁"] {
        assert!(common::has_label_containing(&surface, label), "{label}");
    }
    click("r1");
    draw();
    assert_eq!(*requests.borrow(), ["r1"]);
    // A rejected request leaves the previous model in place.
    assert!(!common::has_label_containing(&surface, "已指定"));
    model.selection.pinned_release = "r1".into();
    adapter.apply(&model);
    draw();
    assert!(common::has_label_containing(&surface, "已指定 r1"));
    click("r2");
    draw();
    assert!(common::has_label_containing(&surface, "已指定 r1"));
    model.selection.pinned_release = "r2".into();
    adapter.apply(&model);
    draw();
    assert!(common::has_label_containing(&surface, "已指定 r2"));
    click("r2");
    assert_eq!(*requests.borrow(), ["r1", "r2", ""]);
    model.selection.pinned_release.clear();
    adapter.apply(&model);
    draw();
    assert!(!common::has_label_containing(&surface, "已指定"));
    window.hide().unwrap();
}
