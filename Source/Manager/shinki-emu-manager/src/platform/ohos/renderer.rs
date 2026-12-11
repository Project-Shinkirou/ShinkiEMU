use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
    pin::Pin,
    rc::{Rc, Weak},
};

use i_slint_core::{
    api::RenderingNotifier, item_tree::ItemTreeRef, items::ItemRef, partial_renderer::DirtyRegion,
    renderer::RendererSealed, textlayout::sharedparley::TextLayoutCache,
};
use slint::{
    PhysicalSize, Window, WindowSize,
    platform::{
        PlatformError, Renderer, WindowAdapter, WindowEvent,
        femtovg_renderer::FemtoVGWGPURenderer,
        software_renderer::{RepaintBufferType, SoftwareRenderer},
    },
};

use super::super::ohos_surface::{NativeWindow, initialize_gpu};
use super::{draw, run_hook, shinki_ohos_present};

unsafe extern "C" {
    fn shinki_ohos_acquire_native_window() -> *mut c_void;
    fn shinki_ohos_release_native_window(window: *mut c_void);
    fn shinki_ohos_configure_gpu_surface(window: *mut c_void) -> i32;
    fn shinki_ohos_configure_software_surface(window: *mut c_void) -> i32;
}

struct WgpuState {
    renderer: FemtoVGWGPURenderer,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: RefCell<wgpu::SurfaceConfiguration>,
    // The surface must be destroyed before its native reference is released.
    native: Rc<NativeWindow>,
}

impl WgpuState {
    fn new(native: Rc<NativeWindow>, size: PhysicalSize) -> Result<Self, String> {
        let result = unsafe { shinki_ohos_configure_gpu_surface(native.as_ptr()) };
        if result != 0 {
            return Err(format!("Failed to set native GPU buffer usage: {result}"));
        }
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        descriptor.backends = wgpu::Backends::GL;
        let instance = wgpu::Instance::new(descriptor);
        let (display, window) = native.handles();
        // The native reference outlives the surface on success and on errors.
        let surface = unsafe {
            instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
                raw_display_handle: Some(display),
                raw_window_handle: window,
            })
        }
        .map_err(|error| error.to_string())?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: Some(&surface),
            ..Default::default()
        }))
        .map_err(|error| error.to_string())?;
        let info = adapter.get_info();
        if info.device_type == wgpu::DeviceType::Cpu {
            return Err(format!("EGL adapter is software-rendered: {}", info.name));
        }
        let adapter_limits = adapter.limits();
        let mut limits =
            wgpu::Limits::downlevel_defaults().using_resolution(adapter_limits.clone());
        if !limits.check_limits(&adapter_limits) {
            limits = wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter_limits);
        }
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("ShinkiEMU OHOS EGL"),
            required_limits: limits,
            required_features: adapter.features()
                & shinki_emu_filter::FilterEngine::format4_features(),
            ..Default::default()
        }))
        .map_err(|error| error.to_string())?;
        let mut config = surface
            .get_default_config(&adapter, size.width, size.height)
            .ok_or("EGL adapter has no supported surface configuration")?;
        config.present_mode = wgpu::PresentMode::Fifo;
        let capabilities = surface.get_capabilities(&adapter);
        if let Some(format) = capabilities.formats.into_iter().find(|format| {
            matches!(
                format,
                wgpu::TextureFormat::Rgba8Unorm | wgpu::TextureFormat::Bgra8Unorm
            )
        }) {
            config.format = format;
        }
        surface.configure(&device, &config);
        let renderer = FemtoVGWGPURenderer::new(instance, device.clone(), queue.clone())
            .map_err(|error| error.to_string())?;
        Ok(Self {
            renderer,
            surface,
            device,
            queue,
            config: RefCell::new(config),
            native,
        })
    }

    fn draw(&self, size: PhysicalSize) -> Result<bool, String> {
        let mut config = self.config.borrow_mut();
        if (config.width, config.height) != (size.width, size.height) {
            config.width = size.width;
            config.height = size.height;
            self.surface.configure(&self.device, &config);
        }
        use wgpu::CurrentSurfaceTexture::*;
        let frame = match self.surface.get_current_texture() {
            Success(frame) => frame,
            stale @ (Suboptimal(_) | Lost | Outdated) => {
                drop(stale);
                self.surface.configure(&self.device, &config);
                return Ok(false);
            }
            Timeout | Occluded => return Ok(false),
            Validation => return Err("EGL surface texture validation failed".into()),
        };
        self.renderer
            .render_to_texture(&frame.texture)
            .map_err(|error| error.to_string())?;
        self.queue.present(frame);
        Ok(true)
    }
}

type Notifier = Rc<RefCell<Option<Box<dyn RenderingNotifier>>>>;

// WindowAdapter::renderer returns a stable reference. The proxy preserves
// Slint's window and notifier while the surface-specific renderer is replaced.
struct OhosRenderer {
    software: SoftwareRenderer,
    gpu: RefCell<Option<Box<WgpuState>>>,
    notifier: Notifier,
}

impl RendererSealed for OhosRenderer {
    fn text_layout_cache(&self) -> Option<&TextLayoutCache> {
        self.software.text_layout_cache()
    }

    fn set_window_adapter(&self, adapter: &Rc<dyn WindowAdapter>) {
        self.software.set_window_adapter(adapter);
    }

    fn window_adapter(&self) -> Option<Rc<dyn WindowAdapter>> {
        self.software.window_adapter()
    }

    fn set_rendering_notifier(
        &self,
        callback: Box<dyn RenderingNotifier>,
    ) -> Result<(), slint::SetRenderingNotifierError> {
        let mut notifier = self.notifier.borrow_mut();
        if notifier.is_some() {
            return Err(slint::SetRenderingNotifierError::AlreadySet);
        }
        *notifier = Some(callback);
        Ok(())
    }

    fn free_graphics_resources(
        &self,
        component: ItemTreeRef,
        items: &mut dyn Iterator<Item = Pin<ItemRef<'_>>>,
    ) -> Result<(), PlatformError> {
        if let Some(gpu) = self.gpu.borrow().as_ref() {
            // FemtoVG evicts resources by component. Software also needs the
            // item iterator to clear any resources cached before a GPU attach.
            gpu.renderer
                .free_graphics_resources(component, &mut std::iter::empty())?;
        }
        self.software.free_graphics_resources(component, items)
    }

    fn mark_dirty_region(&self, region: DirtyRegion) {
        self.software.mark_dirty_region(region);
    }

    fn register_bitmap_font(&self, font: &'static i_slint_core::graphics::BitmapFont) {
        self.software.register_bitmap_font(font);
    }

    fn take_snapshot(&self) -> Result<slint::SharedPixelBuffer<slint::Rgba8Pixel>, PlatformError> {
        match self.gpu.borrow().as_ref() {
            Some(gpu) => gpu.renderer.take_snapshot(),
            None => self.software.take_snapshot(),
        }
    }

    fn supports_transformations(&self) -> bool {
        self.gpu.borrow().is_some() || self.software.supports_transformations()
    }
}

pub(super) struct OhosWindow {
    window: Window,
    renderer: OhosRenderer,
    size: Cell<PhysicalSize>,
    dirty: Cell<bool>,
    software_ready: Cell<bool>,
}

impl OhosWindow {
    pub(super) fn new() -> Rc<Self> {
        Rc::new_cyclic(|weak: &Weak<Self>| Self {
            window: Window::new(weak.clone()),
            renderer: OhosRenderer {
                software: SoftwareRenderer::new_with_repaint_buffer_type(
                    RepaintBufferType::NewBuffer,
                ),
                gpu: RefCell::new(None),
                notifier: Rc::default(),
            },
            size: Cell::default(),
            dirty: Cell::new(true),
            software_ready: Cell::new(false),
        })
    }

    pub(super) fn suspend(&self) {
        self.software_ready.set(false);
        let gpu = self.renderer.gpu.borrow_mut().take();
        drop(gpu);
    }

    pub(super) fn attach(self: &Rc<Self>, choice: &str) {
        if self.software_ready.get() || self.renderer.gpu.borrow().is_some() {
            return;
        }
        let size = self.size.get();
        if size.width == 0 || size.height == 0 {
            return;
        }
        let Some(native) = (unsafe {
            NativeWindow::from_acquired(
                shinki_ohos_acquire_native_window(),
                shinki_ohos_release_native_window,
            )
        }) else {
            return;
        };
        let native = Rc::new(native);
        let result = initialize_gpu(
            choice,
            std::env::var("SHINKI_EMU_OHOS_SOFTWARE").ok().as_deref(),
            std::env::var("WGPU_BACKEND").ok().as_deref(),
            || {
                let gpu = WgpuState::new(native.clone(), size)?;
                gpu.renderer
                    .set_window_adapter(&(self.clone() as Rc<dyn WindowAdapter>));
                let notifier = self.renderer.notifier.clone();
                gpu.renderer
                    .set_rendering_notifier(Box::new(move |state, api: &slint::GraphicsAPI| {
                        if let Some(callback) = notifier.borrow_mut().as_mut() {
                            callback.notify(state, api);
                        }
                    }))
                    .map_err(|error| error.to_string())?;
                Ok(gpu)
            },
        );
        match result {
            Ok(Some(gpu)) => {
                *self.renderer.gpu.borrow_mut() = Some(Box::new(gpu));
            }
            Ok(None) => self.configure_software(&native),
            Err(error) => self.fallback(&native, &error),
        }
        self.request_redraw();
    }

    fn fallback(&self, native: &NativeWindow, error: &str) {
        tracing::warn!(event = "shinki.emu.ohos.gpu_fallback", %error);
        self.configure_software(native);
    }

    fn configure_software(&self, native: &NativeWindow) {
        let result = unsafe { shinki_ohos_configure_software_surface(native.as_ptr()) };
        self.software_ready.set(result == 0);
        if result != 0 {
            tracing::warn!(event = "shinki.emu.ohos.software_surface_failed", result);
        }
    }

    pub(super) fn frame(&self) -> bool {
        let size = self.size.get();
        if size.width == 0 || size.height == 0 || !self.dirty.replace(false) {
            return false;
        }
        let gpu_result = self.renderer.gpu.borrow().as_ref().map(|gpu| {
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| gpu.draw(size)))
                .unwrap_or_else(|_| Err("EGL frame panicked".into()))
        });
        match gpu_result {
            Some(Ok(presented)) => {
                if presented {
                    run_hook(1);
                }
                return !presented;
            }
            Some(Err(error)) => {
                let gpu = self.renderer.gpu.borrow_mut().take().unwrap();
                let native = gpu.native.clone();
                drop(gpu);
                self.fallback(&native, &error);
            }
            None => {}
        }
        if !self.software_ready.get() {
            return false;
        }
        run_hook(0);
        let result = unsafe {
            shinki_ohos_present(
                draw,
                std::ptr::from_ref(&self.renderer.software)
                    .cast_mut()
                    .cast(),
            )
        };
        if result == 0 {
            run_hook(1);
        } else {
            tracing::error!(
                event = "shinki.emu.ohos.present_failed",
                diagnostic_code = "SHINKI_EMU_OHOS_PRESENT",
                result
            );
        }
        result != 0
    }

    pub(super) fn needs_redraw(&self) -> bool {
        let size = self.size.get();
        size.width > 0 && size.height > 0 && self.dirty.get()
    }
}

impl WindowAdapter for OhosWindow {
    fn window(&self) -> &Window {
        &self.window
    }

    fn renderer(&self) -> &dyn Renderer {
        &self.renderer
    }

    fn size(&self) -> PhysicalSize {
        self.size.get()
    }

    fn set_size(&self, size: WindowSize) {
        let scale = self.window.scale_factor();
        self.size.set(size.to_physical(scale));
        self.window.dispatch_event(WindowEvent::Resized {
            size: size.to_logical(scale),
        });
        self.request_redraw();
    }

    fn request_redraw(&self) {
        // The software draw callback may request a redraw while the native
        // surface mutex is held. The event loop schedules vsync after drawing.
        self.dirty.set(true);
    }
}
