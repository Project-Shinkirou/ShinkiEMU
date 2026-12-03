use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

#[path = "../../../../build/android_dynamic.rs"]
mod android_dynamic;

/// Build-time projection of the authoritative inventories. No core manifests or
/// source checkouts are opened, and publication restrictions do not affect use.
pub fn generate(cores: &str, targets: &str, target: &str) -> Result<String, String> {
    let cores: toml::Value =
        toml::from_str(cores).map_err(|error| format!("core inventory: {error}"))?;
    let targets: toml::Value =
        toml::from_str(targets).map_err(|error| format!("target inventory: {error}"))?;
    if text(&cores, "schema")? != "shinki.emu.build_cores.v2"
        || text(&targets, "schema")? != "shinki.emu.build_targets.v1"
    {
        return Err("unsupported build inventory schema".into());
    }
    let declared = array(&targets, "targets")?
        .iter()
        .find(|row| row.get("triple").and_then(toml::Value::as_str) == Some(target));
    let enabled = declared.is_some_and(|row| {
        row.get("blocked")
            .and_then(toml::Value::as_str)
            .unwrap_or_default()
            .is_empty()
    });
    let mut ids = BTreeSet::new();
    let mut family_names = BTreeMap::new();
    let mut output = String::from("static ENTRIES: &[CoreCatalogEntry] = &[\n");
    for core in array(&cores, "cores")? {
        let plugin_id = text(core, "id")?;
        let family_id = text(core, "family_id")?;
        let family_name = text(core, "family_name")?;
        let display_name = text(core, "display_name")?;
        if !valid_plugin_id(plugin_id) || !ids.insert(plugin_id) {
            return Err(format!("invalid or duplicate plugin id: {plugin_id}"));
        }
        if !valid_family_id(family_id)
            || family_name.trim().is_empty()
            || display_name.trim().is_empty()
        {
            return Err(format!(
                "invalid family_id, family_name or display_name for {plugin_id}"
            ));
        }
        // Use the first declared family label even if that implementation is
        // not built for this target; labels must not depend on which core is visible.
        let family_name = *family_names.entry(family_id).or_insert(family_name);
        let supported = enabled && contains_target(core, "supported_targets", target)?;
        let first_party = core.get("attribution").is_none();
        let policy = android_dynamic::parse(core)?;
        let android_dynamic = if supported && android_dynamic::TARGETS.contains(&target) {
            policy.map(|(minimum, requires_context)| {
                let minimum = match minimum {
                    android_dynamic::MinimumRelease::Sequence(sequence) =>
                        format!("AndroidMinimumRelease::Sequence({sequence})"),
                    android_dynamic::MinimumRelease::Semver(version) =>
                        format!("AndroidMinimumRelease::Semver({version:?})"),
                };
                format!("Some(AndroidDynamicPolicy {{ minimum: {minimum}, requires_context: {requires_context} }})")
            })
        } else {
            None
        };
        let android_dynamic = android_dynamic.as_deref().unwrap_or("None");
        writeln!(output,
            "    CoreCatalogEntry {{ plugin_id: {plugin_id:?}, package_id: {plugin_id:?}, family_id: {family_id:?}, family_name: {family_name:?}, display_name: {display_name:?}, first_party: {first_party}, supported: {supported}, android_dynamic: {android_dynamic} }},"
        ).expect("String write");
        if core.get("logical_cores").is_some() {
            for logical in array(core, "logical_cores")? {
                let id = text(logical, "id")?;
                let family = text(logical, "family_id")?;
                let name = text(logical, "family_name")?;
                if !valid_plugin_id(id)
                    || !valid_family_id(family)
                    || name.trim().is_empty()
                    || !ids.insert(id)
                {
                    return Err(format!(
                        "invalid or duplicate logical core {id} in {plugin_id}"
                    ));
                }
                let name = *family_names.entry(family).or_insert(name);
                writeln!(output,
                    "    CoreCatalogEntry {{ plugin_id: {id:?}, package_id: {plugin_id:?}, family_id: {family:?}, family_name: {name:?}, display_name: {display_name:?}, first_party: {first_party}, supported: {supported}, android_dynamic: {android_dynamic} }},"
                ).expect("String write");
            }
        }
    }
    if ids.is_empty() {
        return Err("empty core inventory".into());
    }
    output.push_str("];\n");
    Ok(output)
}

fn valid_plugin_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte))
}

fn valid_family_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id.as_bytes()[0].is_ascii_lowercase()
        && id
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

fn text<'a>(value: &'a toml::Value, key: &str) -> Result<&'a str, String> {
    value
        .get(key)
        .and_then(toml::Value::as_str)
        .ok_or_else(|| format!("missing string field {key}"))
}

fn array<'a>(value: &'a toml::Value, key: &str) -> Result<&'a Vec<toml::Value>, String> {
    value
        .get(key)
        .and_then(toml::Value::as_array)
        .ok_or_else(|| format!("missing array field {key}"))
}

fn contains_target(value: &toml::Value, key: &str, target: &str) -> Result<bool, String> {
    let values = array(value, key)?;
    let mut matched = false;
    for value in values {
        let value = value
            .as_str()
            .ok_or_else(|| format!("non-string target in {key}"))?;
        matched |= value == target;
    }
    Ok(matched)
}
