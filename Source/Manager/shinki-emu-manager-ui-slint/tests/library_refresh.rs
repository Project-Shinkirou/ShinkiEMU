mod common;

use shinki_emu_manager_ui_slint::{App, Library, ManagerWindow, MaterialWindowAdapter, i18n};
use slint::ComponentHandle;
use std::{cell::Cell, rc::Rc};

#[test]
fn toolbar_refresh_respects_library_availability() {
    let surface = common::SoftwarePlatform::install(false);
    let window = ManagerWindow::new().unwrap();
    i18n::apply("zh-CN");
    let app = window.global::<App>();
    let library = window.global::<Library>();
    library.set_prepare_state("ready".into());
    let requests = Rc::new(Cell::new(0));
    let count = requests.clone();
    library.on_prepare(move || count.set(count.get() + 1));
    window.show().unwrap();

    for (width, height, touch) in [(1280, 800, false), (390, 844, true)] {
        window.global::<MaterialWindowAdapter>().set_touch(touch);
        library.set_optical_available(!touch);
        app.set_page("library".into());
        let before = requests.get();
        for enabled in [true, false] {
            library.set_can_refresh(enabled);
            common::render_rgb(&surface, width, height, true);
            let button = common::visible_labeled_item(&surface, "刷新").unwrap();
            common::click_item(&surface, &button);
            assert_eq!(requests.get(), before + 1);
        }
        app.set_page("library-search".into());
        common::render_rgb(&surface, width, height, false);
        assert!(common::visible_labeled_item(&surface, "刷新").is_none());
    }
    window.hide().unwrap();
}
