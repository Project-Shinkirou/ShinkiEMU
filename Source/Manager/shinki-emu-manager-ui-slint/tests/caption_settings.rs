mod common;
use shinki_emu_manager_ui_slint::{App, CaptionPreferences, ManagerWindow, i18n};
use slint::ComponentHandle;
use std::{cell::Cell, rc::Rc};

#[test]
fn caption_preferences_can_be_previewed_restored_and_reset() {
    let surface = common::SoftwarePlatform::install(false);
    let ui = ManagerWindow::new().unwrap();
    i18n::apply("en");
    let app = ui.global::<App>();
    let mut appearance = app.get_appearance();
    appearance.reduce_motion = true;
    app.set_appearance(appearance);
    app.set_page("settings".into());
    ui.show().unwrap();
    let defaults = CaptionPreferences::read(&app);
    let calls = Rc::new(Cell::new(0));
    let count = calls.clone();
    app.on_save_captions(move || count.set(count.get() + 1));
    let render = || common::render_rgb(&surface, 1280, 1100, true);
    render();
    common::click_label(&surface, "Subtitles");
    let initial = render();
    assert_eq!(app.get_settings_category().as_str(), "captions");
    assert!(common::has_label(&surface, "Font size"));
    common::click_label(&surface, "Both");
    render();
    assert_eq!(app.get_caption_mode(), 2);
    common::click_label(&surface, "Bold");
    render();
    assert_eq!(app.get_caption_weight(), 700);
    common::click_label(&surface, "Warm yellow");
    render();
    assert_eq!(app.get_caption_tint(), 1);
    assert!(calls.get() >= 3);
    app.set_caption_font("Noto Sans SC".into());
    app.set_caption_size(28);
    app.set_caption_italic(true);
    app.set_caption_opacity(43);
    let saved = CaptionPreferences::read(&app);
    let styled = render();
    assert_ne!(initial, styled);
    if let Some(dir) = std::env::var_os("SHINKI_CAPTION_TEST_DIR") {
        image::RgbImage::from_raw(1280, 1100, styled)
            .unwrap()
            .save(std::path::PathBuf::from(dir).join("caption-settings.png"))
            .unwrap();
    }
    app.invoke_reset_captions();
    assert_eq!(defaults, CaptionPreferences::read(&app));
    saved.clone().apply(&app);
    assert_eq!(saved, CaptionPreferences::read(&app));
    let mut invalid = saved;
    invalid.size = 10000;
    invalid.opacity = -3;
    invalid.weight = 123;
    invalid.font = "unknown".into();
    invalid.apply(&app);
    assert_eq!(app.get_caption_size(), 50);
    assert_eq!(app.get_caption_opacity(), 0);
    assert_eq!(app.get_caption_weight(), 600);
    assert_eq!(app.get_caption_font().as_str(), "");
}
