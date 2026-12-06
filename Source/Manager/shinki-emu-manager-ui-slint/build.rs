use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    env, fs,
    path::{Path, PathBuf},
};

use rspolib::prelude::*;

#[path = "../../../build/core_adapters.rs"]
mod core_adapters;

/// Bundled translation languages. zh-CN is the source language (msgid = zh text).
const LANGUAGES: [&str; 2] = ["en", "ja"];
const DOMAIN: &str = "shinki-emu-manager-ui-slint";

fn main() {
    let manifest = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("manifest directory"));
    write_adapter_links(&manifest);
    let translations = manifest.join("translations");
    let catalog = load_catalog(&translations);
    write_rust_catalog(&catalog);

    let material = manifest.join("material-1.1.0/material.slint");
    let config = slint_build::CompilerConfiguration::new()
        .with_style("material".into())
        .with_library_paths(HashMap::from([("material".to_string(), material)]))
        .with_bundled_translations(translations)
        .with_default_translation_context(slint_build::DefaultTranslationContext::None);
    slint_build::compile_with_config("ui/main.slint", config).expect("SHINKI_EMU_SLINT_COMPILE");
}

fn write_adapter_links(manifest: &Path) {
    use std::fmt::Write;
    let root = manifest.join("../../..");
    let inventory = root.join("build/cores.toml");
    let lock = root.join("build/core-producers.toml");
    for path in [&inventory, &lock, &root.join("build/core_adapters.rs")] {
        println!("cargo:rerun-if-changed={}", path.display());
    }
    let inventory: toml::Value =
        toml::from_str(&fs::read_to_string(inventory).expect("core inventory"))
            .expect("valid core inventory");
    let lock: toml::Value = toml::from_str(&fs::read_to_string(lock).expect("core producers"))
        .expect("valid core producers");
    let mut sources = String::from("&[\n");
    for core in inventory["cores"].as_array().expect("cores") {
        let id = core["id"].as_str().expect("core id");
        if let Some(adapter) = core_adapters::declared_adapter(&lock, id) {
            writeln!(
                sources,
                "    ({id:?}, {:?}, {:?}),",
                adapter.repo, adapter.commit
            )
            .unwrap();
        }
    }
    sources.push_str("]\n");
    let output = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    fs::write(output.join("adapter-links.rs"), sources).expect("adapter links output");
}

/// msgid -> one translation per entry of `LANGUAGES`.
type Catalog = BTreeMap<String, Vec<String>>;

/// Loads available translations for Rust `tr!()`; missing or incomplete entries fall back to msgid.
fn load_catalog(root: &Path) -> Catalog {
    let mut per_language = Vec::new();
    let mut plurals = BTreeSet::new();
    for language in LANGUAGES {
        let path = root
            .join(language)
            .join("LC_MESSAGES")
            .join(format!("{DOMAIN}.po"));
        println!("cargo:rerun-if-changed={}", path.display());
        let mut entries = BTreeMap::new();
        if let Ok(file) = rspolib::pofile(path.as_path()) {
            for entry in file.entries {
                if entry.obsolete || entry.msgctxt.is_some() || !entry.translated() {
                    continue;
                }
                if entry.msgid_plural.is_some() {
                    plurals.insert(entry.msgid);
                    continue;
                }
                if let Some(msgstr) = entry.msgstr {
                    entries.insert(entry.msgid, msgstr);
                }
            }
        }
        per_language.push(entries);
    }
    let mut catalog = Catalog::new();
    for msgid in per_language.iter().flat_map(BTreeMap::keys) {
        if catalog.contains_key(msgid) || plurals.contains(msgid) {
            continue;
        }
        let row = per_language
            .iter()
            .map(|entries| entries.get(msgid).cloned().unwrap_or_else(|| msgid.clone()))
            .collect();
        catalog.insert(msgid.clone(), row);
    }
    catalog
}

/// Sorted msgid table plus one translation column per language, consumed by `src/i18n.rs`.
fn write_rust_catalog(catalog: &Catalog) {
    let mut code = String::from("pub(crate) static MSGIDS: &[&str] = &[\n");
    for msgid in catalog.keys() {
        code.push_str(&format!("    {msgid:?},\n"));
    }
    code.push_str("];\npub(crate) static TRANSLATIONS: &[&[&str]] = &[\n");
    for column in 0..LANGUAGES.len() {
        code.push_str("    &[\n");
        for row in catalog.values() {
            code.push_str(&format!("        {:?},\n", row[column]));
        }
        code.push_str("    ],\n");
    }
    code.push_str("];\n");
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("SHINKI_EMU_I18N_OUT_DIR"));
    fs::write(out.join("i18n_catalog.rs"), code).expect("SHINKI_EMU_I18N_CATALOG_WRITE");
}
