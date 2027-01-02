use clap::Parser;

#[derive(Parser)]
#[command(version, about = "Windowless ShinkiEMU C ABI and Manager UI runner")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}
#[derive(clap::Subcommand)]
enum Command {
    Run(Box<shinki_emu_headless::Arguments>),
    /// List or read resources from a core's read-only VFS.
    Vfs(shinki_emu_headless::vfs::Arguments),
    #[cfg(feature = "mcp")]
    /// Serve one trusted core over MCP stdio.
    Mcp {
        #[arg(long)]
        core: std::path::PathBuf,
        #[command(flatten)]
        services: shinki_emu_headless::services::ServiceOptions,
        #[command(flatten)]
        diagnostics: shinki_emu_headless::mcp::DiagnosticsOptions,
    },
    Compare(shinki_emu_headless::capture::CompareArguments),
    #[cfg(feature = "manager-ui")]
    Ui(Box<shinki_emu_headless::ui::Arguments>),
}
fn main() -> std::process::ExitCode {
    match Cli::parse().command {
        #[cfg(feature = "mcp")]
        Command::Mcp {
            core,
            services,
            diagnostics,
        } => shinki_emu_headless::mcp::serve_with_diagnostics(
            shinki_emu_headless::mcp::standalone_with_services(core, services),
            diagnostics,
        ),
        Command::Compare(arguments) => shinki_emu_headless::capture::compare_cli(arguments),
        Command::Run(arguments) => shinki_emu_headless::run_cli(*arguments),
        Command::Vfs(arguments) => shinki_emu_headless::vfs::run_cli(arguments),
        #[cfg(feature = "manager-ui")]
        Command::Ui(arguments) => shinki_emu_headless::ui::run_cli(*arguments),
    }
}

#[cfg(all(test, feature = "mcp"))]
#[test]
fn mcp_diagnostics_startup_argument() {
    let Command::Mcp { diagnostics, .. } =
        Cli::try_parse_from(["headless", "mcp", "--core", "fixture"]).unwrap().command
    else { panic!("expected MCP") };
    assert!(diagnostics.diagnostics_dir.is_none());
    let Command::Mcp { diagnostics, .. } =
        Cli::try_parse_from(["headless", "mcp", "--core", "fixture", "--diagnostics-dir", "reports"])
            .unwrap().command
    else { panic!("expected MCP") };
    assert_eq!(diagnostics.diagnostics_dir, Some("reports".into()));
}
