use clap::{Args, Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    name = "cargo xtask",
    about = "ShinkiEMU packaging, release, metadata and CI tools",
    disable_help_subcommand = true
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Args)]
#[group(required = true, multiple = false)]
pub struct Selection {
    #[arg(long)]
    /// Direct a core package request to its owner repository.
    pub core: Option<String>,
    #[arg(long)]
    pub manager: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
pub enum BundledCores {
    /// Legacy alias: iOS/OHOS core assembly is now performed by `shinki-pack assemble`.
    Configured,
    /// Package iOS/OHOS as a 0-core base bundle ready for `shinki-pack assemble`.
    #[default]
    None,
}

impl BundledCores {
    pub fn ensure_supported(self, target: &str) -> anyhow::Result<()> {
        if self == Self::Configured
            && (crate::apple::ios_frameworks::target_supported(target) || target.ends_with("-ohos"))
        {
            anyhow::bail!(
                "iOS/OHOS native core assembly moved to `shinki-pack assemble`; build the base package with `--bundled-cores none`"
            );
        }
        Ok(())
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Configured => "configured",
            Self::None => "none",
        }
    }
}
impl Selection {
    pub fn component(&self) -> &str {
        self.core.as_deref().unwrap_or("manager")
    }
}

#[derive(Subcommand)]
pub enum Command {
    /// Build or serve the experimental browser Manager.
    Web {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// Build a private Apple cross image from SHINKI_APPLE_SDK_DIR.
    AppleImage {
        #[arg(long)]
        target: String,
    },
    /// List every combination; `--json` emits the job matrix of supported rows only.
    Matrix {
        #[arg(long)]
        json: bool,
        /// Drop rows whose CI build another row already performs (the universal Android Manager).
        #[arg(long, requires = "json")]
        ci: bool,
        /// Filter to components affected by changes since this Git ref.
        #[arg(long, requires = "json")]
        since: Option<String>,
        /// Release platform scope; omitted means all inventory platforms.
        #[arg(long, requires = "json", conflicts_with = "since")]
        scope: Option<crate::release::Scope>,
    },
    /// Build and stage a Manager package. Install the cargo-about host tool first.
    Package {
        #[arg(long)]
        target: String,
        #[command(flatten)]
        selection: Selection,
        #[arg(long, default_value = "")]
        version: String,
        #[arg(long)]
        out: PathBuf,
        #[arg(long, value_enum, default_value = "none")]
        bundled_cores: BundledCores,
    },
    /// Plan, prepare or verify Manager packages for the tag release workflow.
    Release {
        /// Use `manager`. Core releases belong to their owner repositories.
        #[arg(long)]
        component: String,
        #[arg(long, required_unless_present_any = ["verify", "dry_run"], conflicts_with_all = ["verify", "dry_run"])]
        target: Option<String>,
        #[arg(long, default_value = "")]
        version: String,
        /// Select the same targets for planning, preparation and verification.
        #[arg(long)]
        scope: Option<crate::release::Scope>,
        /// Require and verify every prepared target in the selected scope.
        #[arg(long, conflicts_with = "dry_run")]
        verify: bool,
        /// Print the release version and targets without building.
        #[arg(long)]
        dry_run: bool,
        #[arg(long, value_enum, default_value = "none")]
        bundled_cores: BundledCores,
    },
    Metadata {
        #[command(subcommand)]
        cmd: crate::metadata::MetadataCommand,
    },
    /// Build and package one Manager CI matrix row.
    Ci {
        #[arg(long)]
        target: String,
        #[arg(long)]
        component: String,
        #[arg(long)]
        report: PathBuf,
        #[arg(long, value_enum, default_value = "none")]
        bundled_cores: BundledCores,
    },
}
