#[cfg(target_os = "android")]
#[path = "core_download/android.rs"]
mod core_download_android;
mod manager_app;
mod metadata_cache;
mod metadata_runtime;
#[cfg(not(any(target_os = "android", target_env = "ohos")))]
mod patch_cli;
mod platform_secret;
use shinki_emu_session_services as text_service;

#[cfg(not(any(target_os = "android", target_env = "ohos")))]
use clap::Parser;
#[cfg(not(any(target_os = "android", target_env = "ohos")))]
use std::process::ExitCode;

// Native VM boot may hold large temporaries. Reserve once per session owner.
const FAMILY_OWNER_STACK_BYTES: usize = 8 * 1024 * 1024;

// Android and OHOS enter via their native app shells.
#[cfg(not(any(target_os = "android", target_env = "ohos")))]
#[derive(Parser)]
#[command(version = shinki_emu_manager::version())]
struct Arguments {
    #[command(subcommand)]
    command: Option<Command>,
}

#[cfg(not(any(target_os = "android", target_env = "ohos")))]
#[derive(clap::Subcommand)]
enum Command {
    /// Run a core and capture frames without creating a window.
    #[cfg(not(target_os = "ios"))]
    Headless(shinki_emu_headless::Arguments),
    /// Play installed games over MCP stdio, using normal player settings.
    #[cfg(not(target_os = "ios"))]
    Mcp,
    /// List or read resources from a core's read-only VFS.
    #[cfg(not(target_os = "ios"))]
    Vfs(shinki_emu_headless::vfs::Arguments),
    /// Render the Manager UI with synthetic data and no OS window.
    HeadlessUi(shinki_emu_headless::ui::Arguments),
    /// Apply trusted offline file patches without starting the GUI or a game session.
    Patch {
        #[command(subcommand)]
        command: patch_cli::Command,
    },
    #[command(flatten)]
    Extension(ExtensionCommand),
}

#[cfg(not(any(target_os = "android", target_env = "ohos")))]
#[derive(clap::Subcommand)]
pub(crate) enum ExtensionCommand {
    /// Install or update a local Luau script or extension ZIP. New entries start disabled.
    #[command(name = "extension-install")]
    Install {
        id: String,
        source: std::path::PathBuf,
    },
    /// Install an explicit extension from an HTTPS catalog.
    #[command(name = "extension-fetch")]
    Fetch { id:String, catalog:String },
    /// Import an extension declared in an installed and verified core.
    #[command(name = "extension-from-core")]
    FromCore { id:String, directory:std::path::PathBuf },
    #[command(name = "extension-enable")]
    Enable {
        id: String,
        #[arg(action = clap::ArgAction::Set)]
        enabled: bool,
    },
    #[command(name = "extension-configure")]
    Configure {
        id: String,
        configuration: std::path::PathBuf,
    },
    #[command(name = "extension-list")]
    List,
}

#[cfg(not(any(target_os = "android", target_env = "ohos")))]
fn main() -> ExitCode {
    #[cfg(target_os = "windows")]
    attach_parent_console();
    let arguments = match Arguments::try_parse() {
        Ok(arguments) => arguments,
        Err(error) => {
            let success = !error.use_stderr();
            let _ = error.print();
            return ExitCode::from(if success { 0 } else { 1 });
        }
    };
    if let Some(command) = arguments.command {
        return match command {
            Command::Patch { command } => patch_cli::run(command),
            #[cfg(not(target_os = "ios"))]
            Command::Mcp => shinki_emu_headless::mcp::manager(manager_app::mcp_launch),
            #[cfg(not(target_os = "ios"))]
            Command::Headless(arguments) => shinki_emu_headless::run_manager_cli(arguments),
            Command::HeadlessUi(arguments) => shinki_emu_headless::ui::run_cli(arguments),
            #[cfg(not(target_os = "ios"))]
            Command::Vfs(arguments) => shinki_emu_headless::vfs::run_cli(arguments),
            Command::Extension(command) => match manager_app::run_extension_command(command) {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    eprintln!("{error}");
                    ExitCode::FAILURE
                }
            },
        };
    }
    shinki_emu_manager_ui_slint::i18n::select_system();
    match manager_app::run_application() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            shinki_emu_manager::platform::report_startup_error(&error.to_string());
            ExitCode::FAILURE
        }
    }
}

/// NativeActivity entry, called on the activity's native thread. Slint's
/// android-activity backend must be installed before `run_application`
/// selects the wgpu-30 renderer; its poll listener forwards lifecycle events.
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: slint::android::AndroidApp) {
    use shinki_emu_manager::platform;
    let result = platform::android::initialize(app.clone())
        .map_err(Box::<dyn std::error::Error>::from)
        .and_then(|()| {
            slint::android::init_with_event_listener(app, platform::android::on_poll_event)
                .map_err(Box::<dyn std::error::Error>::from)
        })
        .and_then(|()| manager_app::run_application());
    if let Err(error) = result {
        tracing::error!(
            event = "shinki.emu.android.startup_failed",
            diagnostic_code = "SHINKI_EMU_ANDROID_STARTUP",
            error = %error
        );
        platform::report_startup_error(&error.to_string());
    }
}

/// Target of the ArkTS shell's NAPI `start(filesDir, cacheDir, receipt)`. The Manager
/// runs on its own thread; ArkTS forwards XComponent and ability events.
#[cfg(target_env = "ohos")]
#[unsafe(no_mangle)]
unsafe extern "C" fn shinki_ohos_start(
    files: *const std::ffi::c_char,
    cache: *const std::ffi::c_char,
    receipt: *const u8,
    receipt_len: usize,
) {
    // Slint layouts and Luau extensions recurse deeply; match desktop main threads.
    const UI_THREAD_STACK_BYTES: usize = 8 * 1024 * 1024;
    unsafe {
        shinki_emu_manager::platform::ohos::start(
            files,
            cache,
            receipt,
            receipt_len,
            UI_THREAD_STACK_BYTES,
            manager_app::run_application,
        )
    }
}

#[cfg(target_os = "windows")]
fn attach_parent_console() {
    // The release GUI subsystem does not inherit a parent console by default.
    // Attach to the parent console when launched from a terminal (never
    // allocating a new console window when launched from Explorer); redirected
    // standard handles remain intact.
    let _ = unsafe {
        windows::Win32::System::Console::AttachConsole(
            windows::Win32::System::Console::ATTACH_PARENT_PROCESS,
        )
    };
}
