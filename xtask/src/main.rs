mod affected;
mod apple;
mod binary;
mod build;
mod ci;
mod cli;
mod core_inputs;
mod cores;
mod dependencies;
mod icon;
mod metadata;
mod ohos;
mod package;
mod release;
mod rust_licenses;
#[path = "../../build/signed_bundle.rs"]
mod signed_bundle;
mod temporary;
use anyhow::Result;
use clap::Parser;
fn main() {
    if let Err(error) = run() {
        eprintln!("{error:#}");
        std::process::exit(1);
    }
}
fn run() -> Result<()> {
    let cli = cli::Cli::parse();
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask repository root");
    let inv = cores::Inventory::load(root)?;
    match cli.command {
        cli::Command::Web { args } => {
            let status = std::process::Command::new(if cfg!(windows) { "python" } else { "python3" })
                .current_dir(root).arg("Platforms/Web/web.py").args(args).status()?;
            anyhow::ensure!(status.success(), "web command failed");
        }
        cli::Command::AppleImage { target } => apple::image(root, &target)?,
        cli::Command::Matrix {
            json,
            ci,
            since,
            scope,
        } => {
            if json {
                let affected = since
                    .map(|reference| affected::since(&inv, &reference))
                    .transpose()?;
                let mut matrix = inv.job_matrix(ci, affected.as_ref())?;
                matrix
                    .include
                    .retain(|row| scope.unwrap_or_default().includes(&row.platform));
                println!("{}", serde_json::to_string(&matrix)?);
            } else {
                for r in inv.rows()? {
                    println!(
                        "{}\t{}\t{}\t{}",
                        r.component,
                        r.target,
                        if r.blocked.is_some() {
                            "blocked"
                        } else {
                            "supported"
                        },
                        r.blocked.unwrap_or_default()
                    );
                }
            }
        }
        cli::Command::Package {
            target,
            selection,
            version,
            out,
            bundled_cores,
        } => {
            let path = package::package(
                &inv,
                &target,
                selection.component(),
                &version,
                &out,
                bundled_cores,
            )?;
            println!("{}", path.display());
        }
        cli::Command::Release {
            component,
            target,
            version,
            scope,
            bundled_cores,
            verify: _,
            dry_run,
        } => {
            release::require_manager(&inv, &component)?;
            let scope = scope.unwrap_or_default();
            if dry_run {
                release::dry_run(&inv, &version, scope, bundled_cores)?;
            } else if let Some(target) = target {
                release::prepare(&inv, &target, &version, scope, bundled_cores)?;
            } else {
                release::verify(&inv, &version, scope, bundled_cores)?;
            }
        }
        cli::Command::Metadata { cmd } => metadata::run(cmd)?,
        cli::Command::Ci {
            target,
            component,
            report,
            bundled_cores,
        } => ci::run(&inv, &target, &component, &report, bundled_cores)?,
    }
    Ok(())
}
