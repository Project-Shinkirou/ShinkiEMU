mod common;

use shinki_emu_manager_ui_slint::{ManagerWindow, Session};
use slint::{
    ComponentHandle, Image, LogicalPosition, Rgb8Pixel, SharedPixelBuffer,
    platform::{PointerEventButton, WindowEvent},
};
use std::{cell::Cell, rc::Rc};

#[test]
fn floating_caption_moves_without_resizing_or_clicking_the_game() {
    let surface = common::SoftwarePlatform::install(false);
    let ui = ManagerWindow::new().unwrap();
    let session = ui.global::<Session>();
    session.set_active(true);
    session.set_phase("running".into());
    session.set_output_aspect(4.0 / 3.0);
    session.set_content_width(4.0);
    session.set_content_height(3.0);
    session.set_raster_width(4.0);
    session.set_raster_height(3.0);
    let mut frame = SharedPixelBuffer::<Rgb8Pixel>::new(4, 3);
    frame.make_mut_slice().fill(Rgb8Pixel {
        r: 155,
        g: 170,
        b: 130,
    });
    session.set_frame(Image::from_rgb8(frame));
    ui.show().unwrap();
    common::resize(&surface, 640, 480, false);
    let render = || {
        let mut buf = vec![Rgb8Pixel::default(); 640 * 480];
        for _ in 0..3 {
            slint::platform::update_timers_and_animations();
            surface.request_redraw();
            surface.draw_if_needed(|r| {
                r.render(&mut buf, 640);
            });
        }
        buf
    };
    let original = render();
    let viewport = ui.get_game_viewport_height();
    session.set_caption_available(true);
    session.set_caption("Subtitle".into());
    let bottom = render();
    assert_eq!(ui.get_game_viewport_height(), viewport);
    let dark = |buf: &[Rgb8Pixel], x: usize, y: usize| buf[640 * y + x].g < 120;
    assert!(!dark(&original, 240, 425));
    assert!(dark(&bottom, 240, 425));
    let clicked = Rc::new(Cell::new(false));
    let flag = clicked.clone();
    session.on_input(move |key, pressed, _| {
        if key == "pointer.primary" && pressed {
            flag.set(true);
        }
    });
    let start = LogicalPosition::new(320., 425.);
    let end = LogicalPosition::new(260., 125.);
    let button = PointerEventButton::Left;
    surface.dispatch_event(WindowEvent::PointerMoved { position: start });
    surface.dispatch_event(WindowEvent::PointerPressed {
        position: start,
        button,
    });
    surface.dispatch_event(WindowEvent::PointerMoved {
        position: LogicalPosition::new(290., 315.),
    });
    render();
    surface.dispatch_event(WindowEvent::PointerMoved { position: end });
    surface.dispatch_event(WindowEvent::PointerReleased {
        position: end,
        button,
    });
    let moved = render();
    assert!(dark(&moved, 180, 125));
    assert!(!dark(&moved, 240, 425));
    assert!(!clicked.get());
    session.set_caption("New line\nSecond line".into());
    assert!(dark(&render(), 180, 125));
    common::click_pos(&surface, start, false);
    assert!(clicked.get());
}
