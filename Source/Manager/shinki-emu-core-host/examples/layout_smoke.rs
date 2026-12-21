//! Run with the built Tilefix dynamic library and a directory containing tilefix.dat.
//! The synthetic TILE v1 input is 54 49 4c 45 01 40 00 30 00 10 60 99 (hex).
use shinki_emu_core_host::{LoadedFamilyPlugin, NativeOpenRequest, no_host_services};
use shinki_emu_manager_core::{
    NativeCancellation,
    model::{FramePoll, WindowState, allocate_session_epoch},
};
fn main() {
    let mut plugin = LoadedFamilyPlugin::load(std::env::args().nth(1).unwrap()).unwrap();
    let epoch = allocate_session_epoch().unwrap();
    let cancellation = NativeCancellation::new(epoch);
    let mut session = plugin
        .open(NativeOpenRequest {
            null_audio: true,
            game_path: std::env::args().nth(2).unwrap(),
            session_epoch: epoch,
            configuration: vec![],
            initial_window: WindowState {
                width: 64,
                height: 48,
                scale_factor: 1.,
                focused: true,
                visible: true,
                suspended: false,
            },
            host: no_host_services(&cancellation),
            text_async: None,
            caption: None,
            view: None,
            gpu_scene: None,
            cancellation,
            render_extent: None,
        })
        .unwrap();
    let mut ready = false;
    for _ in 0..100 {
        if let FramePoll::Ready(_) = session.acquire_frame(None).unwrap() {
            ready = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(ready);
    session.close().unwrap();
    plugin.shutdown().unwrap();
    println!("Tilefix opened, delivered a frame and closed");
}
