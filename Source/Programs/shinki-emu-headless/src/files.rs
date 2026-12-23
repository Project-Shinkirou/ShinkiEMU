use crate::{Error, Result};
use shinki_emu_abi as abi;
use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

pub(crate) fn prepare_output(source: &Path, output: &Path, baseline: Option<&Path>) -> Result<()> {
    let source = fs::canonicalize(source)?;
    let output = resolved_destination(output)?;
    if output.starts_with(&source) {
        return Err(Error::Run(
            "output must be outside the read-only source game".into(),
        ));
    }
    if let Some(baseline) = baseline
        && fs::canonicalize(baseline)? == output
    {
        return Err(Error::Run(
            "output and baseline directories must differ".into(),
        ));
    }
    fs::create_dir_all(output)?;
    Ok(())
}
fn resolved_destination(path: &Path) -> Result<PathBuf> {
    let absolute = std::path::absolute(path)?;
    let mut existing = absolute.as_path();
    let mut missing = Vec::new();
    while !existing.exists() {
        missing.push(
            existing
                .file_name()
                .ok_or_else(|| Error::Run("invalid output directory".into()))?
                .to_owned(),
        );
        existing = existing
            .parent()
            .ok_or_else(|| Error::Run("invalid output directory".into()))?;
    }
    let mut resolved = fs::canonicalize(existing)?;
    for part in missing.into_iter().rev() {
        resolved.push(part);
    }
    Ok(resolved)
}

pub(crate) fn copy_game(source: &Path, destination: &Path) -> Result<()> {
    if !source.is_dir() {
        return Err(Error::Run("game-dir must be a directory".into()));
    }
    fs::create_dir(destination)?;
    copy_tree(source, destination)
}

pub(crate) fn relative_game_directory(value: &str) -> std::result::Result<PathBuf, String> {
    let mut path = PathBuf::new();
    for component in value.split(['/', '\\']) {
        if component.is_empty()
            || matches!(component, "." | "..")
            || component.ends_with(['.', ' '])
            || component.contains(':')
        {
            return Err("copy-out requires a relative directory inside the game".into());
        }
        path.push(component);
    }
    Ok(path)
}

pub(crate) fn export_game_directory(game: &Path, relative: &Path, output: &Path) -> Result<()> {
    let game = fs::canonicalize(game)?;
    let mut source = game.clone();
    for component in relative.components() {
        let std::path::Component::Normal(component) = component else {
            return Err(Error::Run(
                "copy-out requires a game-relative directory".into(),
            ));
        };
        source.push(component);
        let metadata = fs::symlink_metadata(&source)?;
        if is_link(&metadata) || !metadata.is_dir() {
            return Err(Error::Run("copy-out requires a real game directory".into()));
        }
    }
    let destination = output.join("game-copy-out");
    match fs::symlink_metadata(&destination) {
        Ok(_) => return Err(Error::Run("game-copy-out already exists".into())),
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    let staging = tempfile::tempdir_in(output)?;
    let copy = staging.path().join("copy");
    copy_game(&source, &copy)?;
    fs::rename(copy, destination)?;
    Ok(())
}

#[cfg(test)]
#[test]
fn copy_out_materializes_only_the_selected_directory_without_overwriting() {
    let root = tempfile::tempdir().unwrap();
    let game = root.path().join("game");
    let saves = game.join("profile/saves");
    let output = root.path().join("output");
    fs::create_dir_all(&saves).unwrap();
    fs::create_dir(&output).unwrap();
    fs::write(game.join("unrelated"), b"original").unwrap();
    fs::write(saves.join("slot.dat"), b"native save").unwrap();
    let relative = relative_game_directory("profile/saves").unwrap();

    export_game_directory(&game, &relative, &output).unwrap();
    let export = output.join("game-copy-out");
    assert_eq!(fs::read(export.join("slot.dat")).unwrap(), b"native save");
    assert!(!export.join("unrelated").exists());
    assert!(relative_game_directory("profile/../saves").is_err());
    assert!(export_game_directory(&game, &relative, &output).is_err());
}

fn is_link(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return true;
        }
    }
    metadata.is_symlink()
}

fn copy_tree(source: &Path, destination: &Path) -> Result<()> {
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let metadata = entry.metadata()?;
        let to = destination.join(entry.file_name());
        if is_link(&metadata) {
            return Err(Error::Run("game copy rejects symbolic links".into()));
        }
        if metadata.is_dir() {
            fs::create_dir(&to)?;
            copy_tree(&entry.path(), &to)?;
        } else if metadata.is_file() {
            fs::copy(entry.path(), &to)?;
        } else {
            return Err(Error::Run("game copy contains a special file".into()));
        }
    }
    Ok(())
}

pub(crate) fn library(source: &Path, extracted: &Path) -> Result<PathBuf> {
    let root = if source
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"))
    {
        fs::create_dir(extracted)?;
        let mut archive = zip::ZipArchive::new(fs::File::open(source)?)
            .map_err(|error| Error::Run(error.to_string()))?;
        let mut total = 0u64;
        let mut paths = std::collections::BTreeSet::new();
        if archive.len() > 8192 {
            return Err(Error::Run("core ZIP contains too many files".into()));
        }
        for index in 0..archive.len() {
            let mut entry = archive
                .by_index(index)
                .map_err(|error| Error::Run(error.to_string()))?;
            let path = entry
                .enclosed_name()
                .ok_or_else(|| Error::Run("unsafe core ZIP path".into()))?;
            if entry
                .name()
                .map_err(|error| Error::Run(error.to_string()))?
                .contains([':', '\\'])
                || entry.is_symlink()
                || !paths.insert(path.to_string_lossy().to_lowercase())
            {
                return Err(Error::Run("unsafe or duplicate core ZIP entry".into()));
            }
            total = total
                .checked_add(entry.size())
                .ok_or_else(|| Error::Run("core ZIP size overflow".into()))?;
            if total > 2 * 1024 * 1024 * 1024 {
                return Err(Error::Run("core ZIP exceeds 2 GiB".into()));
            }
            let output = extracted.join(path);
            if entry.is_dir() {
                fs::create_dir_all(output)?;
            } else {
                fs::create_dir_all(output.parent().expect("extracted child"))?;
                let copied = std::io::copy(&mut entry, &mut fs::File::create(output)?)?;
                if copied != entry.size() {
                    return Err(Error::Run("truncated core ZIP entry".into()));
                }
            }
        }
        extracted
    } else if source.is_file() {
        return Ok(source.to_owned());
    } else {
        source
    };
    let mut libraries = Vec::new();
    find_library(root, &mut libraries)?;
    match <[PathBuf; 1]>::try_from(libraries) {
        Ok([library]) => Ok(library),
        Err(_) => Err(Error::Run(
            "core directory must contain exactly one library for this platform".into(),
        )),
    }
}
fn find_library(root: &Path, output: &mut Vec<PathBuf>) -> Result<()> {
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            find_library(&entry.path(), output)?;
        } else if entry.file_type()?.is_file()
            && shinki_emu_core_host::is_family_library_path(&entry.path())
        {
            output.push(entry.path());
        }
    }
    Ok(())
}

/// A virtual display, not an OS window. Native geometry/mode requests update
/// this state; modal requests remain interactive and are rejected explicitly.
pub(crate) struct HeadlessWindow {
    pub(crate) ack_single_button_modals: bool,
    session: u64,
    epoch: std::sync::atomic::AtomicU64,
    state: std::sync::Mutex<VirtualDisplay>,
}
struct VirtualDisplay {
    width: u32,
    height: u32,
    x: i32,
    y: i32,
    mode: u32,
    visible: u32,
    minimized: u32,
}
impl HeadlessWindow {
    pub(crate) fn new(session: u64) -> Box<Self> {
        Box::new(Self {
            session,
            ack_single_button_modals: false,
            epoch: std::sync::atomic::AtomicU64::new(1),
            state: std::sync::Mutex::new(VirtualDisplay {
                width: 1280,
                height: 720,
                x: 0,
                y: 0,
                mode: abi::FULLSCREEN_WINDOWED,
                visible: 1,
                minimized: 0,
            }),
        })
    }
    pub(crate) fn service(&self) -> abi::WindowService {
        abi::WindowService {
            context: std::ptr::from_ref(self).cast_mut().cast(),
            request: Some(window_request),
            invalidate: Some(invalidate_window),
        }
    }
}
unsafe extern "C" fn invalidate_window(context: *mut std::ffi::c_void, session: u64, epoch: u64) {
    if let Some(window) = unsafe { context.cast::<HeadlessWindow>().as_ref() }
        && window.session == session
    {
        window
            .epoch
            .fetch_max(epoch, std::sync::atomic::Ordering::AcqRel);
    }
}
unsafe extern "C" fn window_request(
    context: *mut std::ffi::c_void,
    request: *const abi::WindowRequest,
    output: *mut abi::WindowResult,
    error: *mut abi::Error,
) -> abi::Status {
    let (Some(window), Some(request), Some(output)) = (unsafe {
        (
            context.cast::<HeadlessWindow>().as_ref(),
            request.as_ref(),
            output.as_mut(),
        )
    }) else {
        return abi::INVALID_ARGUMENT;
    };
    if request.session_epoch != window.session
        || request.context_epoch < window.epoch.load(std::sync::atomic::Ordering::Acquire)
    {
        return abi::CANCELLED;
    }
    let Ok(mut state) = window.state.lock() else {
        return abi::PANICKED;
    };
    if request.kind == abi::WINDOW_MODAL {
        output.valid_fields = 0;
        output.selected_button = 0;
        output.input.len = 0;
        // Borrow only for the duration of this synchronous ABI call.
        let (Ok(caption), Ok(message), Ok(buttons)) = (unsafe {
            (
                request.caption.text(abi::MAX_MODAL_TEXT),
                request.text.text(abi::MAX_MODAL_TEXT),
                abi::borrowed_array(request.buttons, request.button_count, 16),
            )
        }) else {
            return abi::INVALID_ARGUMENT;
        };
        let notice = format!("{caption:?} {message:?}");
        if window.ack_single_button_modals
            && request.flags == 0
            && let [button] = buttons
        {
            if button.reserved != 0 || unsafe { button.label.text(256) }.is_err() {
                return abi::INVALID_ARGUMENT;
            }
            output.selected_button = button.id;
            output.valid_fields = abi::WINDOW_RESULT_MODAL;
            // Do not let a broken stderr pipe unwind through the C ABI.
            use std::io::Write;
            let _ = writeln!(std::io::stderr(), "Acknowledged modal {notice}");
            return abi::OK;
        }
        if let Some(error) = unsafe { error.as_mut() } {
            error.set(
                "SHINKI_EMU_HEADLESS_WINDOW_REQUEST",
                &format!("modal {notice}"),
            );
        }
        return abi::UNSUPPORTED;
    }
    match request.kind {
        abi::WINDOW_TITLE | abi::WINDOW_ICON | abi::WINDOW_POINTER | abi::WINDOW_QUERY_STATE => {}
        abi::WINDOW_SIZE if request.width > 0 && request.height > 0 => {
            state.width = request.width;
            state.height = request.height;
        }
        abi::WINDOW_POSITION => {
            state.x = request.x;
            state.y = request.y;
        }
        abi::WINDOW_FULLSCREEN if request.flags <= abi::FULLSCREEN_EXCLUSIVE => {
            state.mode = request.flags;
            if request.width > 0 && request.height > 0 {
                state.width = request.width;
                state.height = request.height;
            }
        }
        abi::WINDOW_VISIBILITY if request.flags <= 1 => state.visible = request.flags,
        abi::WINDOW_MINIMIZED if request.flags <= 1 => state.minimized = request.flags,
        _ => {
            if !error.is_null() {
                unsafe {
                    (*error).set(
                        "SHINKI_EMU_HEADLESS_WINDOW_REQUEST",
                        &format!(
                            "unsupported or interactive virtual display request {}",
                            request.kind
                        ),
                    )
                };
            }
            return abi::UNSUPPORTED;
        }
    }
    output.valid_fields = abi::WINDOW_RESULT_SIZE
        | abi::WINDOW_RESULT_POSITION
        | abi::WINDOW_RESULT_MODE
        | abi::WINDOW_RESULT_VISIBILITY
        | abi::WINDOW_RESULT_MINIMIZED;
    output.width = state.width;
    output.height = state.height;
    output.x = state.x;
    output.y = state.y;
    output.fullscreen = state.mode;
    output.visible = state.visible;
    output.minimized = state.minimized;
    abi::OK
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn archive(path: &Path, names: &[&str]) {
        let mut writer = zip::ZipWriter::new(fs::File::create(path).unwrap());
        for name in names {
            writer
                .start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            writer.write_all(b"package path test input").unwrap();
        }
        writer.finish().unwrap();
    }

    #[test]
    fn nested_zip_paths_are_portable_and_parent_traversal_never_escapes() {
        let root = tempfile::tempdir().unwrap();
        let core = format!("shinki_emu_fixture.{}", std::env::consts::DLL_EXTENSION);
        let source = root.path().join("core.zip");
        archive(&source, &[&core, "licenses/rust/example/LICENSE"]);
        let extracted = root.path().join("extracted");
        assert_eq!(library(&source, &extracted).unwrap(), extracted.join(&core));
        assert!(extracted.join("licenses/rust/example/LICENSE").is_file());
        let unsafe_zip = root.path().join("unsafe.zip");
        archive(&unsafe_zip, &["../escaped"]);
        assert!(library(&unsafe_zip, &root.path().join("unsafe")).is_err());
        assert!(!root.path().join("escaped").exists());
    }

    #[test]
    fn modal_ack_requires_opt_in_and_one_non_input_button() {
        let buttons = [11, 42].map(|id| abi::WindowButton {
            id,
            reserved: 0,
            label: abi::Bytes::new(b"OK"),
        });
        let mut request: abi::WindowRequest = unsafe { std::mem::zeroed() };
        request.session_epoch = 7;
        request.context_epoch = 1;
        request.kind = abi::WINDOW_MODAL;
        request.text = abi::Bytes::new(b"startup error");
        request.buttons = buttons.as_ptr();
        request.button_count = 1;
        let mut output: abi::WindowResult = unsafe { std::mem::zeroed() };
        let mut error = abi::Error::default();
        let mut window = HeadlessWindow::new(7);
        let call = |w: &HeadlessWindow,
                    r: &abi::WindowRequest,
                    out: &mut abi::WindowResult,
                    err: &mut abi::Error| {
            let service = w.service();
            unsafe { service.request.unwrap()(service.context, r, out, err) }
        };
        assert_eq!(
            call(&window, &request, &mut output, &mut error),
            abi::UNSUPPORTED
        );
        assert!(
            std::str::from_utf8(&error.message[..error.message_len as usize])
                .unwrap()
                .contains("startup error")
        );
        window.ack_single_button_modals = true;
        assert_eq!(call(&window, &request, &mut output, &mut error), abi::OK);
        assert_eq!(output.selected_button, 11);
        assert_eq!(output.valid_fields, abi::WINDOW_RESULT_MODAL);
        request.flags = abi::MODAL_TEXT_INPUT;
        assert_eq!(
            call(&window, &request, &mut output, &mut error),
            abi::UNSUPPORTED
        );
        assert_eq!(output.valid_fields, 0);
        request.flags = 0;
        request.button_count = 2;
        assert_eq!(
            call(&window, &request, &mut output, &mut error),
            abi::UNSUPPORTED
        );
        request.button_count = 17;
        assert_eq!(
            call(&window, &request, &mut output, &mut error),
            abi::INVALID_ARGUMENT
        );
    }

    #[test]
    fn virtual_display_remembers_geometry_and_never_answers_modals() {
        let window = HeadlessWindow::new(7);
        let service = window.service();
        let mut request: abi::WindowRequest = unsafe { std::mem::zeroed() };
        let mut output: abi::WindowResult = unsafe { std::mem::zeroed() };
        let mut error = abi::Error::default();
        request.session_epoch = 7;
        request.context_epoch = 1;
        request.kind = abi::WINDOW_SIZE;
        request.width = 960;
        request.height = 540;
        let call = |request: &abi::WindowRequest,
                    output: &mut abi::WindowResult,
                    error: &mut abi::Error| unsafe {
            service.request.unwrap()(service.context, request, output, error)
        };
        assert_eq!(call(&request, &mut output, &mut error), abi::OK);
        request.kind = abi::WINDOW_QUERY_STATE;
        assert_eq!(call(&request, &mut output, &mut error), abi::OK);
        assert_eq!((output.width, output.height), (960, 540));
        unsafe { service.invalidate.unwrap()(service.context, 7, 2) };
        assert_eq!(call(&request, &mut output, &mut error), abi::CANCELLED);
        request.context_epoch = 2;
        request.kind = abi::WINDOW_MODAL;
        assert_eq!(call(&request, &mut output, &mut error), abi::UNSUPPORTED);
        assert_eq!(output.selected_button, 0);
    }
}
