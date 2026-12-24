//! Native C-table fixture for host lifecycle and policy tests.
#[cfg(test)]
use crate::LoadedFamilyPlugin;
use parking_lot::Mutex;
use shinki_emu_abi as abi;
use std::{
    cell::RefCell,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
    },
    thread::{JoinHandle, ThreadId},
    time::Duration,
};
#[derive(Clone, Debug)]
pub struct Call {
    pub name: &'static str,
    pub thread: ThreadId,
    pub key: String,
}
pub struct Fixture {
    pub plugin: &'static str,
    pub family: &'static str,
    pub format: &'static str,
    pub confidence: u32,
    pub behavior: Option<abi::BehaviorQuery>,
    pub render: abi::RenderExtentSupport,
    pub marker: Option<&'static str>,
    pub config: bool,
    pub path_field: bool,
    pub config_paths: Option<&'static abi::ConfigPathsV1>,
    pub consume_escape: bool,
    pub routed_input: bool,
    pub pointer_cancel: bool,
    pub patch_transform: bool,
    pub audio_output: bool,
    pub presentation_extensions: bool,
    pub calls: Arc<Mutex<Vec<Call>>>,
    pub entered: Option<std::sync::mpsc::Sender<()>>,
    pub gate: Option<std::sync::mpsc::Receiver<()>>,
    pub close_error: bool,
    pub init_error: bool,
    pub module_owner: bool,
    pub owner_create_error: bool,
    pub owner_destroy_error: bool,
    /// Report SESSION_FINISHED once `state` has been called this many times.
    pub finish_after_polls: Option<u32>,
    /// External trigger: the core reports SESSION_FINISHED while this is set.
    pub finish: Arc<AtomicBool>,
    /// The core accepts this key, then finishes (a game's own exit command).
    pub finish_on_key: Option<&'static str>,
    /// The core finishes while servicing this control (an exit action).
    pub finish_on_control: Option<u32>,
    /// Reject input and controls with INVALID_STATE once finished.
    pub reject_input_after_finish: bool,
    formats: Box<[abi::Bytes]>,
    fields: Box<[abi::ConfigField]>,
    choices: Box<[abi::Bytes]>,
    choice_labels: Box<[abi::Bytes]>,
}
impl Fixture {
    pub fn new(plugin: &'static str, family: &'static str, format: &'static str) -> Self {
        Self {
            plugin,
            family,
            format,
            confidence: 9000,
            behavior: Some(abi::behaviors!(abi::CAP_CPU_SURFACE => 1)),
            render: abi::RenderExtentSupport::default(),
            marker: None,
            config: false,
            path_field: false,
            config_paths: None,
            consume_escape: false,
            routed_input: false,
            pointer_cancel: false,
            patch_transform: false,
            audio_output: false,
            presentation_extensions: false,
            calls: Arc::new(Mutex::new(Vec::new())),
            entered: None,
            gate: None,
            close_error: false,
            init_error: false,
            module_owner: false,
            owner_create_error: false,
            owner_destroy_error: false,
            finish_after_polls: None,
            finish: Arc::new(AtomicBool::new(false)),
            finish_on_key: None,
            finish_on_control: None,
            reject_input_after_finish: false,
            formats: Box::new([]),
            fields: Box::new([]),
            choices: Box::new([]),
            choice_labels: Box::new([]),
        }
    }
}
thread_local! { static FIXTURES: RefCell<[Option<Box<Fixture>>; 4]> = const { RefCell::new([None, None, None, None]) }; }
fn fixture<const N: usize, R>(f: impl FnOnce(&Fixture) -> R) -> R {
    FIXTURES.with(|slots| f(slots.borrow()[N].as_deref().unwrap()))
}
fn record(calls: &Mutex<Vec<Call>>, name: &'static str, key: String) {
    calls.lock().push(Call {
        name,
        thread: std::thread::current().id(),
        key,
    });
}
#[cfg(test)]
pub fn install(slot: usize, value: Fixture) -> LoadedFamilyPlugin {
    try_install(slot, value).unwrap()
}
#[cfg(test)]
pub fn try_install(
    slot: usize,
    value: Fixture,
) -> Result<LoadedFamilyPlugin, crate::FamilyLoadError> {
    unsafe { LoadedFamilyPlugin::from_test_query(prepare_query(slot, value)) }
}

/// Install an available native entry without querying or initializing it.
pub fn prepare_query(slot: usize, mut value: Fixture) -> abi::Query {
    value.formats = vec![abi::Bytes::new(value.format.as_bytes())].into_boxed_slice();
    let mut fields = Vec::new();
    if value.config {
        value.choices =
            vec![abi::Bytes::new(b"direct"), abi::Bytes::new(b"title")].into_boxed_slice();
        value.choice_labels = vec![
            abi::Bytes::new("直接进入脚本".as_bytes()),
            abi::Bytes::new("标题菜单启动".as_bytes()),
        ]
        .into_boxed_slice();
        fields.push(abi::ConfigField {
            id: abi::Bytes::new(b"launch_mode"),
            label: abi::Bytes::new(b"Launch mode"),
            group: abi::Bytes::new(b"Startup"),
            default_value: abi::ConfigValue {
                kind: abi::VALUE_ENUM,
                reserved: 0,
                integer: 0,
                number: 0.0,
                text: abi::Bytes::new(b"direct"),
            },
            integer_min: 0,
            integer_max: 0,
            number_min: 0.0,
            number_max: 0.0,
            max_bytes: 0,
            flags: 0,
            choices: value.choices.as_ptr(),
            choice_count: value.choices.len(),
            description: abi::Bytes::EMPTY,
            choice_labels: value.choice_labels.as_ptr(),
            step: 0.0,
            unit: abi::Bytes::EMPTY,
        });
    }
    if value.path_field {
        fields.push(abi::ConfigField {
            id: abi::Bytes::new(b"palette_file"),
            label: abi::Bytes::new(b"Palette"),
            group: abi::Bytes::new(b"Files"),
            default_value: abi::ConfigValue {
                kind: abi::VALUE_STRING,
                reserved: 0,
                integer: 0,
                number: 0.0,
                text: abi::Bytes::EMPTY,
            },
            integer_min: 0,
            integer_max: 0,
            number_min: 0.0,
            number_max: 0.0,
            max_bytes: 1024,
            flags: abi::CONFIG_FLAG_FILE_PATH | abi::CONFIG_FLAG_GAME_RELATIVE,
            choices: std::ptr::null(),
            choice_count: 0,
            description: abi::Bytes::EMPTY,
            choice_labels: std::ptr::null(),
            step: 0.0,
            unit: abi::Bytes::EMPTY,
        });
    }
    value.fields = fields.into_boxed_slice();
    FIXTURES.with(|slots| slots.borrow_mut()[slot] = Some(Box::new(value)));
    match slot {
        0 => query::<0>,
        1 => query::<1>,
        2 => query::<2>,
        3 => query::<3>,
        _ => panic!("fixture slot"),
    }
}
unsafe extern "C" fn initialize<const N: usize>(
    diagnostics: *const abi::Diagnostics,
    error: *mut abi::Error,
) -> abi::Status {
    if diagnostics.is_null() {
        return abi::INVALID_ARGUMENT;
    }
    fixture::<N, _>(|v| {
        record(&v.calls, "initialize", String::new());
        if v.init_error {
            unsafe {
                (*error).set(
                    "SHINKI_EMU_FAMILY_DIAGNOSTIC_INIT",
                    "diagnostic bridge conflict",
                );
            }
            abi::CORE_ERROR
        } else {
            abi::OK
        }
    })
}
unsafe extern "C" fn describe<const N: usize>(
    out: *mut abi::Descriptor,
    _: *mut abi::Error,
) -> abi::Status {
    fixture::<N, _>(|v| {
        record(&v.calls, "describe", String::new());
        unsafe {
            out.write(abi::Descriptor {
                header: abi::Header::of::<abi::Descriptor>(),
                family_id: abi::Bytes::new(v.family.as_bytes()),
                plugin_id: abi::Bytes::new(v.plugin.as_bytes()),
                version: abi::Bytes::new(b"1.0.0"),
                behavior: v.behavior,
                formats: v.formats.as_ptr(),
                format_count: v.formats.len(),
                configuration: v.fields.as_ptr(),
                configuration_count: v.fields.len(),
                display_name: abi::Bytes::new(v.plugin.as_bytes()),
                family_name: abi::Bytes::new(v.family.as_bytes()),
                render: v.render,
            });
        }
    });
    abi::OK
}
unsafe extern "C" fn probe<const N: usize>(
    path: abi::Bytes,
    out: *mut abi::ProbeResult,
    _: *mut abi::Error,
) -> abi::Status {
    fixture::<N, _>(|v| {
        record(&v.calls, "probe", String::new());
        let path = unsafe { path.text(4096) }.unwrap();
        if v.marker
            .is_some_and(|marker| !std::path::Path::new(path).join(marker).is_file())
        {
            return abi::NO_MATCH;
        }
        unsafe {
            out.write(abi::ProbeResult {
                game_id: abi::Bytes::new(b"fixture-game"),
                format: abi::Bytes::new(v.format.as_bytes()),
                confidence_permyriad: v.confidence,
                reserved: 0,
            });
        }
        abi::OK
    })
}
fn info(raster: abi::Extent) -> abi::SurfaceInfo {
    let raster = if raster == abi::Extent::default() {
        abi::Extent {
            width: 1,
            height: 1,
        }
    } else {
        raster
    };
    abi::SurfaceInfo {
        kind: abi::SURFACE_CPU,
        pixel_format: abi::PIXEL_RGBA8,
        color: abi::COLOR_SRGB,
        alpha: abi::ALPHA_OPAQUE,
        rows: abi::ROWS_TOP_DOWN,
        logical: abi::Extent {
            width: 1,
            height: 1,
        },
        raster,
        stride: u64::from(raster.width) * 4,
    }
}
struct Session {
    epoch: u64,
    surface: abi::SurfaceInfo,
    pixels: Arc<[u8]>,
    generation: Arc<AtomicU64>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
    calls: Arc<Mutex<Vec<Call>>>,
    close_error: bool,
    polls: AtomicU32,
    finish_after_polls: Option<u32>,
    finish: Arc<AtomicBool>,
    finish_on_key: Option<&'static str>,
    finish_on_control: Option<u32>,
    reject_input_after_finish: bool,
}
impl Session {
    fn finished(&self) -> bool {
        self.finish.load(Ordering::Acquire)
    }
    fn reject(&self, error: *mut abi::Error) -> Option<abi::Status> {
        if !(self.reject_input_after_finish && self.finished()) {
            return None;
        }
        if !error.is_null() {
            unsafe {
                (*error).set("SHINKI_EMU_TEST_FINISHED", "session already finished");
            }
        }
        Some(abi::INVALID_STATE)
    }
}
unsafe extern "C" fn open<const N: usize>(
    raw: *const abi::OpenRequest,
    out: *mut abi::OpenResult,
    error: *mut abi::Error,
) -> abi::Status {
    let sink = match unsafe { shinki_emu_sdk::host_audio::HostAudioSink::from_request(raw) } {
        Ok(s) => s,
        Err(e) => return e,
    };
    if let Some(sink) = sink {
        use shinki_emu_sdk::runtime::AudioSink;
        if !matches!(sink.write(vec![0.125; 8192]), Ok(Some(_))) || sink.flush().is_err() {
            return abi::CORE_ERROR;
        }
        let Ok(p) = sink.progress() else {
            return abi::CORE_ERROR;
        };
        if p.accepted_frames < 4096 || p.played_frames > p.accepted_frames {
            return abi::CORE_ERROR;
        }
        // Some deployed V1 consumers match only the service name.
        let request = unsafe { &*raw };
        let services = unsafe { std::slice::from_raw_parts(request.services, request.service_count) };
        let audio_entries = services.iter().filter(|e| {
            (unsafe { e.name.as_slice(128) }) == Ok(abi::AUDIO_OUTPUT_EXTENSION)
        });
        if audio_entries.count() != 1 {
            return abi::INVALID_ARGUMENT;
        }
        if !matches!(sink.discard_pending(), Ok(true))
            || !matches!(sink.progress_v2(), Ok(Some(p)) if p.generation == 1 && p.played_frames + p.discarded_frames == p.accepted_frames)
            || !matches!(sink.write(vec![-0.125; 1024]), Ok(Some(_)))
        {
            return abi::CORE_ERROR;
        }
        fixture::<N, _>(|v| record(&v.calls, "audio", "mixed".into()));
    }
    let raw = unsafe { &*raw };
    fixture::<N, _>(|v| {
        let entries = match unsafe {
            abi::borrowed_array(
                raw.configuration,
                raw.configuration_count,
                abi::MAX_CONFIG_FIELDS,
            )
        } {
            Ok(entries) => entries,
            Err(status) => return status,
        };
        let mut enums = Vec::new();
        for entry in entries
            .iter()
            .filter(|entry| entry.value.kind == abi::VALUE_ENUM)
        {
            let (Ok(id), Ok(value)) = (unsafe { entry.id.text(abi::MAX_CONFIG_TEXT) }, unsafe {
                entry.value.text.text(abi::MAX_CONFIG_TEXT)
            }) else {
                return abi::INVALID_ARGUMENT;
            };
            enums.push(format!("{id}={value}"));
        }
        record(&v.calls, "open", enums.join(","));
        if let Some(entered) = &v.entered {
            let _ = entered.send(());
        }
        if let Some(gate) = &v.gate {
            let _ = gate.recv();
        }
        if unsafe {
            raw.host.cancellation.is_cancelled.unwrap()(
                raw.host.cancellation.context,
                raw.session_epoch,
            )
        } != 0
        {
            unsafe {
                (*error).set("SHINKI_EMU_TEST_OPEN_CANCELLED", "cancelled while opening");
            }
            return abi::CANCELLED;
        }
        if v.module_owner == raw.module_owner.is_null() {
            unsafe {
                (*error).set(
                    "SHINKI_EMU_TEST_MODULE_OWNER",
                    "module owner presence does not match the extension",
                );
            }
            return abi::INVALID_ARGUMENT;
        }
        if v.render
            .validate_request(v.render != Default::default(), raw.render_extent)
            .is_err()
        {
            unsafe {
                (*error).set(
                    "SHINKI_EMU_TEST_RENDER_EXTENT",
                    "requested render extent is outside fixture support",
                );
            }
            return abi::INVALID_ARGUMENT;
        }
        if v.module_owner {
            let owner = unsafe { &*raw.module_owner.cast::<Resources>() };
            record(&owner.calls, "module_use", String::new());
        }
        let generation = Arc::new(AtomicU64::new(1));
        let stop = Arc::new(AtomicBool::new(false));
        let producer_generation = generation.clone();
        let producer_stop = stop.clone();
        let worker = std::thread::spawn(move || {
            while !producer_stop.load(Ordering::Acquire) {
                std::thread::sleep(Duration::from_millis(2));
                producer_generation.fetch_add(1, Ordering::AcqRel);
            }
        });
        let surface = info(raw.render_extent);
        let pixel_count = surface.raster.width as usize * surface.raster.height as usize;
        let session = Box::new(Session {
            epoch: raw.session_epoch,
            surface,
            pixels: [23, 45, 67, 255].repeat(pixel_count).into(),
            generation,
            stop,
            worker: Some(worker),
            calls: v.calls.clone(),
            close_error: v.close_error,
            polls: AtomicU32::new(0),
            finish_after_polls: v.finish_after_polls,
            // Self-triggered finishes belong to one session; the external
            // trigger is shared so a test can end whichever session runs.
            finish: if v.finish_after_polls.is_some()
                || v.finish_on_key.is_some()
                || v.finish_on_control.is_some()
            {
                Arc::new(AtomicBool::new(false))
            } else {
                v.finish.clone()
            },
            finish_on_key: v.finish_on_key,
            finish_on_control: v.finish_on_control,
            reject_input_after_finish: v.reject_input_after_finish,
        });
        unsafe {
            out.write(abi::OpenResult {
                session: Box::into_raw(session).cast(),
                context_epoch: 1,
                output_epoch: 1,
                surface,
            });
        }
        abi::OK
    })
}
unsafe extern "C" fn input(
    handle: abi::Session,
    values: *const abi::InputEvent,
    count: usize,
    error: *mut abi::Error,
) -> abi::Status {
    let session = unsafe { &*handle.cast::<Session>() };
    for value in unsafe { abi::borrowed_array(values, count, 4096) }.unwrap() {
        if let Some(status) = session.reject(error) {
            record(&session.calls, "input_rejected", String::new());
            return status;
        }
        let key = unsafe { value.physical_key.text(256) }.unwrap();
        let description = match value.kind {
            abi::INPUT_POINTER_MOVE => "pointer-move".to_owned(),
            abi::INPUT_POINTER_BUTTON => format!("button:{}:{}", value.button, value.pressed),
            abi::INPUT_POINTER_CANCEL => format!("cancel:{}", value.button),
            _ => key.to_owned(),
        };
        record(&session.calls, "input", description);
        if session.finish_on_key == Some(key) {
            session.finish.store(true, Ordering::Release);
        }
    }
    abi::OK
}
unsafe extern "C" fn control(
    handle: abi::Session,
    command: u32,
    error: *mut abi::Error,
) -> abi::Status {
    let session = unsafe { &*handle.cast::<Session>() };
    record(&session.calls, "control", String::new());
    if session.finish_on_control == Some(command) {
        session.finish.store(true, Ordering::Release);
    }
    if let Some(status) = session.reject(error) {
        return status;
    }
    if command == 0x1002 {
        if !error.is_null() {
            unsafe {
                (*error).set(
                    "SHINKI_EMU_TEST_ACTION_UNAVAILABLE",
                    "test action unavailable",
                );
            }
        }
        return abi::INVALID_STATE;
    }
    abi::OK
}
unsafe extern "C" fn state(
    handle: abi::Session,
    out: *mut abi::SessionState,
    _: *mut abi::Error,
) -> abi::Status {
    let session = unsafe { &*handle.cast::<Session>() };
    record(&session.calls, "state", String::new());
    let polls = session.polls.fetch_add(1, Ordering::AcqRel) + 1;
    if session
        .finish_after_polls
        .is_some_and(|after| polls >= after)
    {
        session.finish.store(true, Ordering::Release);
    }
    unsafe {
        out.write(abi::SessionState {
            state: if session.finished() {
                abi::SESSION_FINISHED
            } else {
                abi::SESSION_RUNNING
            },
            flags: 0,
            context_epoch: 1,
            output_epoch: 1,
            error: abi::Error::default(),
        });
    }
    abi::OK
}
unsafe extern "C" fn release(owner: *mut std::ffi::c_void) {
    drop(unsafe { Box::from_raw(owner.cast::<Arc<[u8]>>()) });
}
unsafe extern "C" fn frame(
    handle: abi::Session,
    after: abi::FrameIdentity,
    out: *mut abi::FrameSurface,
    _: *mut abi::Error,
) -> abi::Status {
    let session = unsafe { &*handle.cast::<Session>() };
    record(&session.calls, "frame", String::new());
    let identity = abi::FrameIdentity {
        session_epoch: session.epoch,
        output_epoch: 1,
        generation: session.generation.load(Ordering::Acquire),
    };
    let (state, cpu) = if after == identity {
        (
            abi::FRAME_UNCHANGED,
            abi::CpuLease {
                pixels: abi::Bytes::EMPTY,
                owner: std::ptr::null_mut(),
                release: None,
            },
        )
    } else {
        let bytes = Box::new(session.pixels.clone());
        let pixels = abi::Bytes::new(&bytes);
        (
            abi::FRAME_READY,
            abi::CpuLease {
                pixels,
                owner: Box::into_raw(bytes).cast(),
                release: Some(release),
            },
        )
    };
    unsafe {
        out.write(abi::FrameSurface {
            state,
            reserved: 0,
            identity,
            timestamp_ns: identity.generation * 2_000_000,
            info: session.surface,
            cpu,
        });
    }
    abi::OK
}
unsafe extern "C" fn cancel(handle: abi::Session) {
    let session = unsafe { &*handle.cast::<Session>() };
    session.stop.store(true, Ordering::Release);
}
unsafe extern "C" fn close(handle: abi::Session, error: *mut abi::Error) -> abi::Status {
    let mut session = unsafe { Box::from_raw(handle.cast::<Session>()) };
    session.stop.store(true, Ordering::Release);
    session.worker.take().unwrap().join().unwrap();
    record(&session.calls, "close", String::new());
    if session.close_error {
        unsafe {
            (*error).set("SHINKI_EMU_TEST_CLOSE", "close failed after cleanup");
        }
        abi::CORE_ERROR
    } else {
        abi::OK
    }
}
struct Resources {
    calls: Arc<Mutex<Vec<Call>>>,
    destroy_error: bool,
}
unsafe extern "C" fn create_owner<const N: usize>(
    out: *mut abi::ModuleOwner,
    error: *mut abi::Error,
) -> abi::Status {
    fixture::<N, _>(|fixture| {
        record(&fixture.calls, "module_create", String::new());
        unsafe {
            *out = Box::into_raw(Box::new(Resources {
                calls: fixture.calls.clone(),
                destroy_error: fixture.owner_destroy_error,
            }))
            .cast();
        }
        // Exercise host cleanup for a core that violates the null-on-error rule.
        if fixture.owner_create_error {
            unsafe {
                (*error).set(
                    "SHINKI_EMU_TEST_MODULE_CREATE",
                    "owner initialization failed",
                );
            }
            abi::CORE_ERROR
        } else {
            abi::OK
        }
    })
}
unsafe extern "C" fn destroy_owner(
    handle: abi::ModuleOwner,
    error: *mut abi::Error,
) -> abi::Status {
    let owner = unsafe { Box::from_raw(handle.cast::<Resources>()) };
    record(&owner.calls, "module_destroy", String::new());
    if owner.destroy_error {
        unsafe {
            (*error).set(
                "SHINKI_EMU_TEST_MODULE_DESTROY",
                "owner destroyed with an error",
            );
        }
        abi::CORE_ERROR
    } else {
        abi::OK
    }
}
struct OwnerTable<const N: usize>;
impl<const N: usize> OwnerTable<N> {
    const API: abi::ModuleOwnerApi = abi::ModuleOwnerApi {
        header: abi::ModuleOwnerApi::HEADER,
        create: Some(create_owner::<N>),
        destroy: Some(destroy_owner),
    };
}
static TEST_MENU: [abi::SessionMenuItem; 1] = [abi::SessionMenuItem {
    control: 0x1001,
    icon: abi::MENU_ICON_GENERIC,
    label: abi::Bytes::from_static("测试动作".as_bytes()),
}];
static TEST_MENU_API: abi::SessionMenuApi = abi::SessionMenuApi {
    header: abi::SessionMenuApi::HEADER,
    items: TEST_MENU.as_ptr(),
    count: 1,
};

unsafe extern "C" fn patch_transform<const N: usize>(
    operation: abi::Bytes,
    input: abi::Bytes,
    params: abi::Bytes,
    context: *mut std::ffi::c_void,
    write: Option<abi::PatchWrite>,
    _: *mut abi::Error,
) -> abi::Status {
    if unsafe { operation.as_slice(64) } != Ok(b"xor-byte-v1".as_slice()) {
        return abi::UNSUPPORTED;
    }
    let (Ok([input]), Ok(b"{\"mask\":\"5\"}"), Some(write)) = (
        unsafe { input.as_slice(1) },
        unsafe { params.as_slice(32) },
        write,
    ) else {
        return abi::INVALID_ARGUMENT;
    };
    // Fixture lookup is thread-local: a call off the native owner fails.
    fixture::<N, _>(|value| record(&value.calls, "patch_transform", String::new()));
    unsafe { write(context, abi::Bytes::new(&[*input ^ 5])) }
}

struct PatchTable<const N: usize>;
impl<const N: usize> PatchTable<N> {
    const API: abi::PatchTransformV1 = abi::PatchTransformV1 {
        header: abi::PatchTransformV1::HEADER,
        transform: Some(patch_transform::<N>),
    };
}

struct PresentationTables<const N: usize>;
impl<const N: usize> PresentationTables<N> {
    const PAUSE: abi::SessionPauseV1 = abi::SessionPauseV1 {
        header: abi::SessionPauseV1::HEADER,
        set_paused: Some(set_paused::<N>),
    };
    const PACING: abi::FramePacingV1 = abi::FramePacingV1 {
        header: abi::FramePacingV1::HEADER,
        update: Some(update_frame_pacing::<N>),
    };
    const EXTENT: abi::DynamicRenderExtentV1 = abi::DynamicRenderExtentV1 {
        header: abi::DynamicRenderExtentV1::HEADER,
        request: Some(request_render_extent::<N>),
    };
}

unsafe extern "C" fn set_paused<const N: usize>(
    _session: abi::Session,
    paused: u32,
    _: *mut abi::Error,
) -> abi::Status {
    fixture::<N, _>(|fixture| record(&fixture.calls, "session_pause", paused.to_string()));
    abi::OK
}

unsafe extern "C" fn update_frame_pacing<const N: usize>(
    _session: abi::Session,
    hint: abi::FramePacingHint,
) -> abi::Status {
    fixture::<N, _>(|fixture| {
        record(
            &fixture.calls,
            "frame_pacing",
            hint.minimum_interval_ns.to_string(),
        );
    });
    abi::OK
}

unsafe extern "C" fn request_render_extent<const N: usize>(
    _session: abi::Session,
    extent: abi::Extent,
) -> abi::Status {
    fixture::<N, _>(|fixture| {
        record(
            &fixture.calls,
            "dynamic_extent",
            format!("{}x{}", extent.width, extent.height),
        );
    });
    abi::OK
}

unsafe extern "C" fn extension<const N: usize>(
    name: abi::Bytes,
    version: u32,
    output: *mut *const std::ffi::c_void,
) -> abi::Status {
    unsafe { abi::extensions_v1(resolve_v1::<N>, name, version, output) }
}

unsafe extern "C" fn resolve_v1<const N: usize>(
    id: abi::Bytes,
    version: u32,
    out: *mut *const std::ffi::c_void,
) -> abi::Status {
    unsafe {
        *out = std::ptr::null();
    }
    let name = match unsafe { id.as_slice(128) } {
        Ok(name) => name,
        Err(_) => return abi::UNSUPPORTED,
    };
    if let Some(table)=Table::<N>::STANDARD.resolve(name, version) {
        unsafe {out.write(table)};
        return abi::OK;
    }
    if name == abi::AUDIO_OUTPUT_EXTENSION
        && version == abi::AUDIO_OUTPUT_VERSION
        && fixture::<N, _>(|v| v.audio_output)
    {
        unsafe { *out = std::ptr::addr_of!(abi::AUDIO_OUTPUT_MARKER).cast() };
        return abi::OK;
    }
    if version == 1 && fixture::<N, _>(|value| value.presentation_extensions) {
        if name == abi::SESSION_PAUSE_EXTENSION {
            unsafe {
                *out = (&PresentationTables::<N>::PAUSE as *const abi::SessionPauseV1).cast()
            };
            return abi::OK;
        }
        if name == abi::FRAME_PACING_EXTENSION {
            unsafe {
                *out = (&PresentationTables::<N>::PACING as *const abi::FramePacingV1).cast()
            };
            return abi::OK;
        }
        if name == abi::DYNAMIC_RENDER_EXTENT_EXTENSION {
            unsafe {
                *out =
                    (&PresentationTables::<N>::EXTENT as *const abi::DynamicRenderExtentV1).cast()
            };
            return abi::OK;
        }
    }
    if name == abi::INPUT_EXTENSION
        && version == abi::INPUT_VERSION
        && fixture::<N, _>(|v| v.routed_input)
    {
        unsafe extern "C" fn dispatch<const CONSUME: bool>(
            handle: abi::Session,
            event: *const abi::RoutedInput,
            handled: *mut u32,
            _: *mut abi::Error,
        ) -> abi::Status {
            let session = unsafe { &*handle.cast::<Session>() };
            let e = unsafe { *event };
            record(
                &session.calls,
                "routed",
                format!("{}:{}:{}:{}", e.kind, e.id, e.code, e.displayed.generation),
            );
            unsafe { handled.write((CONSUME || e.id == 1) as u32) };
            abi::OK
        }
        static CONSUMED: abi::InputV1 = abi::InputV1 {
            dispatch: Some(dispatch::<true>),
            ..INPUT
        };
        static INPUT: abi::InputV1 = abi::InputV1 {
            header: abi::Header::of::<abi::InputV1>(),
            mode: abi::INPUT_CONTACT,
            flags: abi::HANDLE_BACK | abi::PREFER_TOUCH,
            tap: 0,
            swipe_up: 0,
            dispatch: Some(dispatch::<false>),
        };
        let table = if fixture::<N, _>(|v| v.consume_escape) {
            &CONSUMED
        } else {
            &INPUT
        };
        unsafe { *out = std::ptr::from_ref(table).cast() };
        return abi::OK;
    }
    if name == abi::INPUT_POINTER_CANCEL_EXTENSION
        && version == abi::INPUT_POINTER_CANCEL_VERSION
        && fixture::<N, _>(|value| value.pointer_cancel)
    {
        static HEADER: abi::Header = abi::Header::of::<abi::Header>();
        unsafe { *out = (&HEADER as *const abi::Header).cast() };
        return abi::OK;
    }
    if name == abi::SESSION_MENU_EXTENSION && version == abi::SESSION_MENU_VERSION {
        unsafe {
            *out = (&TEST_MENU_API as *const abi::SessionMenuApi).cast();
        }
        return abi::OK;
    }
    if name == abi::CONFIG_PATHS_EXTENSION
        && version == abi::CONFIG_PATHS_VERSION
        && let Some(paths) = fixture::<N, _>(|value| value.config_paths)
    {
        unsafe { *out = (paths as *const abi::ConfigPathsV1).cast() };
        return abi::OK;
    }
    if name == abi::PATCH_TRANSFORM_EXTENSION
        && version == abi::PATCH_TRANSFORM_VERSION
        && fixture::<N, _>(|value| value.patch_transform)
    {
        unsafe { *out = (&PatchTable::<N>::API as *const abi::PatchTransformV1).cast() };
        return abi::OK;
    }
    if version != abi::MODULE_OWNER_VERSION
        || name != abi::MODULE_OWNER_EXTENSION
        || !fixture::<N, _>(|value| value.module_owner)
    {
        return abi::UNSUPPORTED;
    }
    unsafe {
        *out = (&OwnerTable::<N>::API as *const abi::ModuleOwnerApi).cast();
    }
    abi::OK
}
struct Table<const N: usize>;
impl<const N: usize> Table<N> {
    const STANDARD: abi::StandardExtensions = abi::standard_extensions!(
        Some(initialize::<N>), Some(probe::<N>), Some(control), Some(frame)
    );
    const API: abi::CoreApi = abi::CoreApi {
        header: abi::Header::of::<abi::CoreApi>(),
        layout: abi::CORE_LAYOUT,
        describe: Some(describe::<N>),
        open: Some(open::<N>),
        input: Some(input),
        state: Some(state),
        cancel: Some(cancel),
        close: Some(close),
        extension: Some(extension::<N>),
    };
}
unsafe extern "C" fn query<const N: usize>(
    version: u32,
    out: *mut *const abi::CoreApi,
) -> abi::Status {
    unsafe {
        *out = std::ptr::null();
    }
    if version != abi::ABI_VERSION {
        return abi::UNSUPPORTED;
    }
    unsafe {
        *out = &Table::<N>::API;
    }
    abi::OK
}
