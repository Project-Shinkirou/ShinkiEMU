//! `matrix --json --since <ref>`: schedule Manager if its build inputs changed.
use crate::{cores::Inventory, dependencies};
use anyhow::{Result, bail};
use std::process::Command;

pub struct Affected(bool);

impl Affected {
    pub fn manager(&self) -> bool {
        self.0
    }
}

/// Compare `HEAD` with `reference`, including the paths on both sides of a rename.
pub fn since(inv: &Inventory, reference: &str) -> Result<Affected> {
    if reference.starts_with('-') {
        bail!("--since takes a Git ref, not an option: {reference}");
    }
    let git = |args: &[&str]| {
        dependencies::capture(Command::new("git").arg("-C").arg(&inv.root).args(args))
    };
    let base = String::from_utf8(git(&[
        "rev-parse",
        "--verify",
        "--end-of-options",
        &format!("{reference}^{{commit}}"),
    ])?)?
    .trim()
    .to_owned();
    let names = String::from_utf8(git(&[
        "diff",
        "--name-only",
        "--no-renames",
        "-z",
        &base,
        "HEAD",
        "--",
    ])?)?;
    Ok(Affected(names.split('\0').any(is_build_input)))
}

fn is_build_input(path: &str) -> bool {
    !path.is_empty()
        && !path.ends_with(".md")
        && !path.starts_with("Docs/")
        && !path.starts_with("docs/")
        && !path.starts_with("Metadata/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manager_inventory_and_native_input_pins_affect_the_manager_build() {
        for path in [
            "build/cores.toml",
            "build/core-producers.toml",
            "Cargo.lock",
            "Source/Manager/shinki-emu-manager/src/main.rs",
        ] {
            assert!(is_build_input(path), "{path}");
        }
        for path in [
            "",
            "README.md",
            "Docs/en/core-abi.html",
            "Metadata/baseline.json",
        ] {
            assert!(!is_build_input(path), "{path}");
        }
    }
}
