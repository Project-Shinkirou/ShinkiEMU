//! Local startup options only; no diagnostic path is accepted from MCP tools.
use shinki_emu_core_host::diagnostic_log::{FILE_NAME, FileLogGuard, install_file_only};
use std::{fs, path::PathBuf};

#[derive(Debug, Default, clap::Args)]
pub struct Options {
    /// Opt in to private rotating JSONL diagnostics in a fresh subdirectory.
    /// Standard output remains reserved for the MCP protocol.
    #[arg(long)]
    pub diagnostics_dir: Option<PathBuf>,
}

impl Options {
    pub(super) fn install(self) -> Result<Option<FileLogGuard>, &'static str> {
        let Some(directory) = self.diagnostics_dir else {
            return Ok(None);
        };
        let filter = match std::env::var("RUST_LOG") {
            Ok(filter) => filter,
            Err(std::env::VarError::NotPresent) => "info".into(),
            Err(_) => return Err("SHINKI_EMU_MCP_DIAGNOSTIC_FILTER_INVALID"),
        };
        // A fresh directory avoids colliding rotating writers or overwriting
        // a pre-existing diagnostic file. Only the explicit local CLI opts in.
        let failure = "SHINKI_EMU_MCP_DIAGNOSTIC_DIRECTORY_UNAVAILABLE";
        fs::create_dir_all(&directory).map_err(|_| failure)?;
        let private = tempfile::Builder::new()
            .prefix("mcp-")
            .tempdir_in(directory)
            .map_err(|_| failure)?;
        // Fail at startup if the requested location cannot be written.
        fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(private.path().join(FILE_NAME))
            .map_err(|_| failure)?;
        let log = install_file_only(private.path(), &filter)
            .map_err(|_| "SHINKI_EMU_MCP_DIAGNOSTIC_INSTALL_FAILED")?;
        let directory = private.keep();
        // The caller already chose the parent. Don't echo an absolute path
        // or even a native diagnostic on the protocol stream.
        if let Some(name) = directory.file_name() {
            eprintln!("MCP diagnostics: {}/{FILE_NAME}", name.to_string_lossy());
        }
        Ok(Some(log))
    }
}

/// Records only facts observed by the existing owner. Native records may
/// supply their own epoch, but the ABI has no mandatory session field, so
/// the sink never guesses one for an asynchronous native callback.
pub(super) struct SessionScope {
    enabled: bool,
    epoch: u64,
    opened: bool,
    cleanup_observed: bool,
}
impl SessionScope {
    pub(super) fn new(enabled: bool, epoch: u64) -> Self {
        if enabled {
            tracing::info!(
                event = "shinki.emu.mcp.owner_entered",
                session_epoch = epoch
            );
        }
        Self {
            enabled,
            epoch,
            opened: false,
            cleanup_observed: false,
        }
    }

    pub(super) fn opened(&mut self) {
        self.opened = true;
        if self.enabled {
            tracing::info!(
                event = "shinki.emu.mcp.session_opened",
                session_epoch = self.epoch
            );
        }
    }

    pub(super) fn cleaned(&mut self, services_closed: bool, native_closed: bool, shutdown: bool) {
        self.cleanup_observed = true;
        if self.enabled {
            if services_closed && native_closed && shutdown {
                tracing::info!(
                    event = "shinki.emu.mcp.cleanup_completed",
                    session_epoch = self.epoch,
                    services_closed,
                    native_closed,
                    shutdown,
                );
            } else {
                tracing::error!(
                    event = "shinki.emu.mcp.cleanup_failed",
                    session_epoch = self.epoch,
                    services_closed,
                    native_closed,
                    shutdown,
                );
            }
        }
    }
}
impl Drop for SessionScope {
    fn drop(&mut self) {
        if self.enabled {
            tracing::info!(
                event = "shinki.emu.mcp.owner_exited",
                session_epoch = self.epoch,
                native_opened = self.opened,
                cleanup_observed = self.cleanup_observed,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    #[derive(Parser)]
    struct Cli {
        #[command(flatten)]
        diagnostics: Options,
    }

    #[test]
    fn default_does_not_install_diagnostics() {
        let cli = Cli::try_parse_from(["mcp"]).unwrap();
        assert!(cli.diagnostics.diagnostics_dir.is_none());
        assert!(cli.diagnostics.install().unwrap().is_none());
    }

    #[test]
    fn path_is_only_a_local_startup_option() {
        let cli = Cli::try_parse_from(["mcp", "--diagnostics-dir", "reports"]).unwrap();
        assert_eq!(
            cli.diagnostics.diagnostics_dir,
            Some(PathBuf::from("reports"))
        );
    }

    #[test]
    fn invalid_directory_is_rejected_before_installing() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("not-a-directory");
        fs::write(&file, b"untouched").unwrap();
        let options = Options {
            diagnostics_dir: Some(file.clone()),
        };
        assert!(options.install().is_err());
        assert_eq!(fs::read(file).unwrap(), b"untouched");
    }

    #[test]
    fn owner_receipts_distinguish_observed_cleanup_from_scope_exit() {
        // Use a subprocess to exercise the actual optional installer and
        // process-lifetime logging without altering other tests' globals.
        let directory = tempfile::tempdir().unwrap();
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "mcp::diagnostics::tests::owner_fixture_child",
                "--nocapture",
            ])
            .env("SHINKI_EMU_MCP_DIAG_FIXTURE", directory.path())
            .env_remove("RUST_LOG")
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        let stdout = String::from_utf8(output.stdout).unwrap();
        assert!(!stdout.contains("shinki.emu.mcp."));
        let children: Vec<_> = fs::read_dir(directory.path())
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(children.len(), 1);
        let text = fs::read_to_string(children[0].path().join(FILE_NAME)).unwrap();
        let rows: Vec<serde_json::Value> = text
            .lines()
            .map(|s| serde_json::from_str(s).unwrap())
            .collect();
        let has = |event: &str, epoch: u64, fields: &[(&str, bool)]| {
            rows.iter().any(|r| {
                r["event"] == event
                    && r["fields"]["session_epoch"] == epoch
                    && fields.iter().all(|(k, v)| r["fields"][*k] == *v)
            })
        };
        assert!(has("shinki.emu.mcp.owner_entered", 7, &[]));
        assert!(has("shinki.emu.mcp.session_opened", 7, &[]));
        assert!(has(
            "shinki.emu.mcp.cleanup_completed",
            7,
            &[
                ("services_closed", true),
                ("native_closed", true),
                ("shutdown", true)
            ]
        ));
        assert!(has(
            "shinki.emu.mcp.owner_exited",
            7,
            &[("native_opened", true), ("cleanup_observed", true)]
        ));
        assert!(has(
            "shinki.emu.mcp.owner_exited",
            8,
            &[("native_opened", false), ("cleanup_observed", false)]
        ));
        assert!(has(
            "shinki.emu.mcp.cleanup_failed",
            9,
            &[
                ("services_closed", true),
                ("native_closed", true),
                ("shutdown", false)
            ]
        ));
        assert!(!has("shinki.emu.mcp.cleanup_completed", 8, &[]));
        assert!(!has("shinki.emu.mcp.owner_entered", 6, &[]));
    }

    #[test]
    fn owner_fixture_child() {
        let Some(directory) = std::env::var_os("SHINKI_EMU_MCP_DIAG_FIXTURE") else {
            return;
        };
        let _log = Options {
            diagnostics_dir: Some(directory.into()),
        }
        .install()
        .unwrap()
        .unwrap();
        let _disabled = SessionScope::new(false, 6);
        {
            let mut scope = SessionScope::new(true, 7);
            scope.opened();
            scope.cleaned(true, true, true);
        }
        {
            let _scope = SessionScope::new(true, 8);
        }
        {
            let mut scope = SessionScope::new(true, 9);
            scope.opened();
            scope.cleaned(true, true, false);
        }
    }
}
