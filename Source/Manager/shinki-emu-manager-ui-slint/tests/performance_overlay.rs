mod common;

use std::{cell::Cell, rc::Rc};

use shinki_emu_manager_ui_slint::{
    App, FilterPerfRow, ManagerWindow, Performance, PerformanceStats, Session, i18n,
};
use slint::{
    ComponentHandle, Image, LogicalPosition, ModelRc, Rgb8Pixel, SharedPixelBuffer, VecModel,
};

#[test]
fn performance_overlay_is_toggled_from_game_filters_and_passes_game_input() {
    const WIDTH: usize = 640;
    const HEIGHT: usize = 480;
    const GAME: Rgb8Pixel = Rgb8Pixel {
        r: 85,
        g: 102,
        b: 77,
    };
    let surface = common::SoftwarePlatform::install(false);
    let ui = ManagerWindow::new().unwrap();
    i18n::apply("en");
    let app = ui.global::<App>();
    let mut appearance = app.get_appearance();
    appearance.reduce_motion = true;
    app.set_appearance(appearance);
    let session = ui.global::<Session>();
    session.set_active(true);
    session.set_phase("running".into());
    session.set_output_aspect(4.0 / 3.0);
    session.set_raster_width(4.0);
    session.set_raster_height(3.0);
    session.set_content_width(4.0);
    session.set_content_height(3.0);
    let mut frame = SharedPixelBuffer::<Rgb8Pixel>::new(4, 3);
    frame.make_mut_slice().fill(GAME);
    session.set_frame(Image::from_rgb8(frame));
    ui.show().unwrap();
    common::resize(&surface, WIDTH as u32, HEIGHT as u32, false);

    let render = || {
        let mut pixels = vec![Rgb8Pixel::default(); WIDTH * HEIGHT];
        for _ in 0..3 {
            slint::platform::update_timers_and_animations();
            surface.request_redraw();
            surface.draw_if_needed(|renderer| {
                renderer.render(&mut pixels, WIDTH);
            });
        }
        pixels
    };
    let click = |position| common::click_pos(&surface, position, false);

    let performance = ui.global::<Performance>();
    let weak = ui.as_weak();
    performance.on_set_visible(move |enabled| {
        weak.unwrap().global::<Performance>().set_visible(enabled);
    });
    session.set_menu_open(true);
    session.set_menu_page("filters".into());
    render();
    let toggle = common::visible_labeled_item(&surface, "Performance overlay")
        .expect("performance overlay toggle in the filter menu");
    let center = toggle.map_to_native_window(toggle.geometry().center());
    click(LogicalPosition::new(center.x, center.y));
    assert!(performance.get_visible());
    assert!(session.get_menu_open());
    session.set_menu_open(false);

    performance.set_stats(PerformanceStats {
        core_resolution: "640 × 480".into(),
        display_resolution: "800 × 600".into(),
        game_fps: "60.0 FPS".into(),
        filter_fps: "58.0 FPS".into(),
        host_time: "0.25 ms".into(),
        stages: ModelRc::new(VecModel::from(vec![FilterPerfRow {
            label: "Scale2x".into(),
            cpu: "0.031".into(),
            gpu: "—".into(),
        }])),
    });
    let pixels = render();
    let hud_background = pixels[20 * WIDTH + 16];
    assert_ne!(hud_background, GAME, "the game has a visible overlay");
    assert!(
        hud_background.g > 27,
        "the overlay lets the game color show through"
    );
    assert_eq!(pixels[HEIGHT / 2 * WIDTH + WIDTH / 2], GAME);

    let pressed = Rc::new(Cell::new(false));
    let observed = pressed.clone();
    session.on_input(move |control, down, _| {
        if control == "pointer.primary" && down {
            observed.set(true);
        }
    });
    click(LogicalPosition::new(20.0, 20.0));
    assert!(
        pressed.get(),
        "HUD does not intercept clicks meant for the game"
    );
}
