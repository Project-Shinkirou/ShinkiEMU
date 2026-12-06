#![allow(dead_code)]

use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
    sync::Mutex,
    time::{Duration, Instant},
};

use i_slint_core::accessibility::{AccessibilityAction, SupportedAccessibilityAction};
use slint::{
    LogicalPosition, LogicalSize, PhysicalSize, Rgb8Pixel, SharedString,
    platform::{
        EventLoopProxy, Platform, PointerEventButton, WindowAdapter, WindowEvent,
        software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
    },
    private_unstable_api::re_exports::{AccessibleStringProperty, ItemRc, Key, WindowInner},
};

type Job = Box<dyn FnOnce() + Send>;

static JOBS: Mutex<Vec<Job>> = Mutex::new(Vec::new());

struct Proxy;

impl EventLoopProxy for Proxy {
    fn quit_event_loop(&self) -> Result<(), slint::EventLoopError> {
        Ok(())
    }
    fn invoke_from_event_loop(&self, event: Job) -> Result<(), slint::EventLoopError> {
        JOBS.lock().expect("job queue").push(event);
        Ok(())
    }
}

pub fn run_jobs() {
    let jobs = std::mem::take(&mut *JOBS.lock().expect("job queue"));
    for job in jobs {
        job();
    }
}

pub fn jobs_empty() -> bool {
    JOBS.lock().expect("job queue").is_empty()
}

pub struct SoftwarePlatform {
    pub window: Rc<MinimalSoftwareWindow>,
    pub start: Option<Instant>,
    pub clock_offset: Rc<Cell<Duration>>,
    pub cover_jobs: bool,
    pub opened_urls: Rc<RefCell<Vec<String>>>,
}

impl SoftwarePlatform {
    pub fn install(timed: bool) -> Rc<MinimalSoftwareWindow> {
        let software = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        Self::install_with(software.clone(), timed.then(Instant::now), false);
        software
    }

    pub fn install_with(
        window: Rc<MinimalSoftwareWindow>,
        start: Option<Instant>,
        cover_jobs: bool,
    ) -> (Rc<Cell<Duration>>, Rc<RefCell<Vec<String>>>) {
        let clock_offset = Rc::new(Cell::new(Duration::ZERO));
        let opened_urls = Rc::new(RefCell::new(Vec::new()));
        slint::platform::set_platform(Box::new(Self {
            window,
            start,
            clock_offset: clock_offset.clone(),
            cover_jobs,
            opened_urls: opened_urls.clone(),
        }))
        .expect("software platform");
        (clock_offset, opened_urls)
    }
}

impl Platform for SoftwarePlatform {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(self.window.clone())
    }
    fn duration_since_start(&self) -> Duration {
        self.start.map_or(Duration::ZERO, |start| start.elapsed()) + self.clock_offset.get()
    }
    fn new_event_loop_proxy(&self) -> Option<Box<dyn EventLoopProxy>> {
        self.cover_jobs
            .then(|| Box::new(Proxy) as Box<dyn EventLoopProxy>)
    }
    fn open_url(&self, url: &str) -> Result<(), slint::PlatformError> {
        self.opened_urls.borrow_mut().push(url.to_owned());
        Ok(())
    }
}

pub fn resize(software: &MinimalSoftwareWindow, width: u32, height: u32, scale_event: bool) {
    software.set_size(PhysicalSize::new(width, height));
    if scale_event {
        software.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: 1.0 });
    }
    software.dispatch_event(WindowEvent::Resized {
        size: LogicalSize::new(width as f32, height as f32),
    });
}

pub fn render_rgb(software: &MinimalSoftwareWindow, width: u32, height: u32, resize_first: bool) -> Vec<u8> {
    if resize_first {
        resize(software, width, height, false);
    }
    let mut pixels = vec![Rgb8Pixel::default(); (width * height) as usize];
    for _ in 0..3 {
        slint::platform::update_timers_and_animations();
        software.request_redraw();
        software.draw_if_needed(|renderer| {
            renderer.render(&mut pixels, width as usize);
        });
    }
    pixels.iter().flat_map(|p| [p.r, p.g, p.b]).collect()
}

pub fn render_rgba(
    software: &MinimalSoftwareWindow,
    width: u32,
    height: u32,
    max_frames: usize,
    min_frames: usize,
    sleep_ms: u64,
    drain_jobs: bool,
) -> Vec<u8> {
    resize(software, width, height, true);
    let mut pixels = vec![Rgb8Pixel::default(); (width * height) as usize];
    for frame in 0..max_frames {
        if drain_jobs {
            run_jobs();
        }
        slint::platform::update_timers_and_animations();
        software.request_redraw();
        software.draw_if_needed(|renderer| {
            renderer.render(&mut pixels, width as usize);
        });
        let idle = !drain_jobs || jobs_empty();
        if frame >= min_frames && idle && !software.window().has_active_animations() {
            break;
        }
        std::thread::sleep(Duration::from_millis(sleep_ms));
    }
    pixels.iter().flat_map(|p| [p.r, p.g, p.b, 255]).collect()
}

pub fn all_items(software: &MinimalSoftwareWindow) -> Vec<ItemRc> {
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
        stack.extend(std::iter::successors(item.first_child(), ItemRc::next_sibling));
        found.push(item);
    }
    found
}

pub fn matching_label(
    software: &MinimalSoftwareWindow,
    mut pred: impl FnMut(&str, &ItemRc) -> bool,
) -> Option<ItemRc> {
    all_items(software).into_iter().find(|item| {
        item.accessible_string_property(AccessibleStringProperty::Label)
            .is_some_and(|label| pred(label.as_str(), item))
    })
}

pub fn has_label(software: &MinimalSoftwareWindow, expected: &str) -> bool {
    matching_label(software, |label, _| label == expected).is_some()
}

pub fn has_label_containing(software: &MinimalSoftwareWindow, needle: &str) -> bool {
    matching_label(software, |label, _| label.contains(needle)).is_some()
}

pub fn has_description_containing(software: &MinimalSoftwareWindow, needle: &str) -> bool {
    all_items(software).into_iter().any(|item| {
        item.accessible_string_property(AccessibleStringProperty::Description)
            .is_some_and(|desc| desc.as_str().contains(needle))
    })
}

pub fn invoke_label(software: &MinimalSoftwareWindow, expected: &str) {
    let item = matching_label(software, |label, item| {
        label == expected
            && item
                .supported_accessibility_actions()
                .contains(SupportedAccessibilityAction::Default)
    })
    .unwrap_or_else(|| panic!("actionable item not found: {expected}"));
    item.accessible_action(&AccessibilityAction::Default);
}

pub fn visible_labeled_item(software: &MinimalSoftwareWindow, label: &str) -> Option<ItemRc> {
    let window = WindowInner::from_pub(software.window());
    let mut stack = vec![window.window_item_rc()?];
    while let Some(item) = stack.pop() {
        stack.extend(std::iter::successors(item.first_child(), ItemRc::next_sibling));
        if item.is_visible()
            && item
                .accessible_string_property(AccessibleStringProperty::Label)
                .is_some_and(|text| text.as_str() == label)
        {
            return Some(item);
        }
    }
    None
}

pub fn click_pos(software: &MinimalSoftwareWindow, position: LogicalPosition, reset_hover: bool) {
    software.dispatch_event(WindowEvent::PointerMoved { position });
    software.dispatch_event(WindowEvent::PointerPressed {
        position,
        button: PointerEventButton::Left,
    });
    software.dispatch_event(WindowEvent::PointerReleased {
        position,
        button: PointerEventButton::Left,
    });
    if reset_hover {
        software.dispatch_event(WindowEvent::PointerMoved {
            position: LogicalPosition::new(0.0, 0.0),
        });
    }
}

pub fn click_item(software: &MinimalSoftwareWindow, item: &ItemRc) {
    let center = item.map_to_native_window(item.geometry().center());
    click_pos(software, LogicalPosition::new(center.x, center.y), false);
}

pub fn click_label(software: &MinimalSoftwareWindow, expected: &str) {
    let item = matching_label(software, |label, _| label == expected)
        .unwrap_or_else(|| panic!("clickable item not found: {expected}"));
    click_item(software, &item);
}

pub fn press_key(software: &MinimalSoftwareWindow, key: impl Into<SharedString>) {
    let text = key.into();
    software.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    software.dispatch_event(WindowEvent::KeyReleased { text });
}

pub fn type_text(software: &MinimalSoftwareWindow, text: &str) {
    for ch in text.chars() {
        press_key(software, ch.to_string());
    }
}

pub fn save_rgba_png(dir: &Option<PathBuf>, name: &str, width: u32, height: u32, rgba: Vec<u8>) {
    let Some(dir) = dir else { return };
    std::fs::create_dir_all(dir).expect("create screenshot dir");
    image::RgbaImage::from_raw(width, height, rgba)
        .expect("rgba dimensions")
        .save(dir.join(format!("{name}-{width}x{height}.png")))
        .expect("write png");
}

pub fn key_press(software: &MinimalSoftwareWindow, key: Key) {
    press_key(software, key);
}
