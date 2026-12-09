mod common;

use std::path::PathBuf;

use shinki_emu_manager_ui_slint::{
    App, GameCard, Library, ManagerWindow, MaterialWindowAdapter, i18n,
};
use slint::{
    ComponentHandle, Image, LogicalPosition, ModelRc, Rgb8Pixel, SharedPixelBuffer, VecModel,
    platform::WindowEvent,
};

#[test]
fn library_toolbar_tooltip_renders_above_game_grid_and_clears_on_leave_or_press() {
    const WIDTH: usize = 960;
    const HEIGHT: usize = 640;
    const COVER: Rgb8Pixel = Rgb8Pixel {
        r: 40,
        g: 235,
        b: 120,
    };

    let surface = common::SoftwarePlatform::install(false);
    let ui = ManagerWindow::new().unwrap();
    i18n::apply("zh-CN");

    let app = ui.global::<App>();
    let mut appearance = app.get_appearance();
    appearance.reduce_motion = true;
    appearance.view_mode = "grid".into();
    app.set_appearance(appearance);

    let mut cover_buf = SharedPixelBuffer::<Rgb8Pixel>::new(180, 240);
    cover_buf.make_mut_slice().fill(COVER);
    let cover = Image::from_rgb8(cover_buf);

    let games: Vec<GameCard> = (0..12)
        .map(|idx| GameCard {
            id: format!("game-{idx}").into(),
            title: format!("Test Game {idx}").into(),
            cover: cover.clone(),
            ready: true,
            ..Default::default()
        })
        .collect();

    let library = ui.global::<Library>();
    library.set_total_count(games.len() as i32);
    library.set_games(ModelRc::new(VecModel::from(games)));

    ui.show().unwrap();
    common::resize(&surface, WIDTH as u32, HEIGHT as u32, true);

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

    let baseline = render();

    // Hover over "添加文件夹" in the library toolbar; at 960x640 its tooltip drops
    // directly onto the top edge of the 4th game cover card in the grid below.
    let folder_btn = common::visible_labeled_item(&surface, "添加文件夹")
        .expect("add-folder IconButton in library toolbar");
    let rect = folder_btn.geometry();
    let top_left = folder_btn.map_to_native_window(rect.origin);
    let center = folder_btn.map_to_native_window(rect.center());

    surface.dispatch_event(WindowEvent::PointerMoved {
        position: LogicalPosition::new(center.x, center.y),
    });
    let hovered = render();

    let adapter = ui.global::<MaterialWindowAdapter>();
    assert_eq!(adapter.get_tooltip_text().as_str(), "添加文件夹");

    if let Ok(dir) = std::env::var("SHINKI_TOOLTIP_SHOT_DIR") {
        let rgba: Vec<u8> = hovered
            .iter()
            .flat_map(|p| [p.r, p.g, p.b, 255])
            .collect();
        common::save_rgba_png(
            &Some(PathBuf::from(dir)),
            "library-tooltip-hover",
            WIDTH as u32,
            HEIGHT as u32,
            rgba,
        );
    }

    // Verify that where the baseline frame had bright green cover pixels directly
    // below the toolbar button, the hovered frame paints the ToolTip overlay ON TOP
    // of the cover card (not underneath it).
    let tip_y_start = (top_left.y + rect.size.height).round() as usize;
    let tip_y_end = (tip_y_start + 36).min(HEIGHT);
    let tip_x_start = (top_left.x - 40.0).max(0.0).round() as usize;
    let tip_x_end = (top_left.x + rect.size.width + 40.0)
        .min(WIDTH as f32)
        .round() as usize;

    let mut overlapping_cover_pixels = 0usize;
    let mut tooltip_over_cover_pixels = 0usize;
    for y in tip_y_start..tip_y_end {
        for x in tip_x_start..tip_x_end {
            let base = baseline[y * WIDTH + x];
            let hov = hovered[y * WIDTH + x];
            let is_cover = base.g > 200 && base.r < 90 && base.b < 160;
            if is_cover {
                overlapping_cover_pixels += 1;
                // Tooltip pixel replaced the green cover pixel (inverse_surface is neutral/blue-tinted, not bright green).
                let still_cover = hov.g > 200 && hov.r < 90 && hov.b < 160;
                if !still_cover && hov != base {
                    tooltip_over_cover_pixels += 1;
                }
            }
        }
    }

    assert!(
        overlapping_cover_pixels > 200,
        "expected game cover card directly below toolbar button (found {overlapping_cover_pixels} cover pixels)"
    );
    assert!(
        tooltip_over_cover_pixels > 100,
        "expected tooltip to paint over the game cover card, not behind it (only {tooltip_over_cover_pixels} tooltip pixels over {overlapping_cover_pixels} cover pixels)"
    );

    // Pressing down hides the tooltip immediately before click release.
    surface.dispatch_event(WindowEvent::PointerPressed {
        position: LogicalPosition::new(center.x, center.y),
        button: slint::platform::PointerEventButton::Left,
    });
    render();
    assert_eq!(adapter.get_tooltip_text().as_str(), "");

    // Moving hover onto the far-right "下载" button shows its tooltip cleanly, then
    // moving away clears it and restores the baseline frame pixel-for-pixel.
    let download_btn = common::visible_labeled_item(&surface, "下载")
        .expect("download IconButton in library toolbar");
    let download_center = download_btn.map_to_native_window(download_btn.geometry().center());
    surface.dispatch_event(WindowEvent::PointerReleased {
        position: LogicalPosition::new(download_center.x, download_center.y),
        button: slint::platform::PointerEventButton::Left,
    });
    surface.dispatch_event(WindowEvent::PointerMoved {
        position: LogicalPosition::new(download_center.x, download_center.y),
    });
    render();
    assert_eq!(adapter.get_tooltip_text().as_str(), "下载");

    surface.dispatch_event(WindowEvent::PointerMoved {
        position: LogicalPosition::new(4.0, 4.0),
    });
    let cleared = render();
    assert_eq!(adapter.get_tooltip_text().as_str(), "");
    assert_eq!(cleared, baseline);

    // The play button must keep its hit target while taking the hover from
    // the cover underneath. Each pointer dispatch can change the hover chain.
    let play =
        common::visible_labeled_item(&surface, "开始游戏").expect("stable play button target");
    let play_center = play.map_to_native_window(play.geometry().center());
    surface.dispatch_event(WindowEvent::PointerMoved {
        position: LogicalPosition::new(play_center.x, play_center.y - 48.0),
    });
    render();
    for _ in 0..4 {
        surface.dispatch_event(WindowEvent::PointerMoved {
            position: LogicalPosition::new(play_center.x, play_center.y),
        });
        render();
        assert_eq!(adapter.get_tooltip_text().as_str(), "开始游戏");
    }

    let launched = std::rc::Rc::new(std::cell::Cell::new(false));
    let observed = launched.clone();
    library.on_launch(move |_| observed.set(true));
    surface.dispatch_event(WindowEvent::PointerPressed {
        position: LogicalPosition::new(play_center.x, play_center.y),
        button: slint::platform::PointerEventButton::Left,
    });
    surface.dispatch_event(WindowEvent::PointerReleased {
        position: LogicalPosition::new(play_center.x, play_center.y),
        button: slint::platform::PointerEventButton::Left,
    });
    assert!(launched.get());
}
