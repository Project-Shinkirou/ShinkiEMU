use std::fmt::Write;

/// Generate the host's engine vocabulary independently of package admission.
pub fn generate_families(cores: &str, families: &str) -> Result<String, String> {
    let cores: toml::Value = toml::from_str(cores).map_err(|err| err.to_string())?;
    let vocabulary: toml::Value = toml::from_str(families).map_err(|err| err.to_string())?;
    let table = vocabulary
        .get("families")
        .and_then(toml::Value::as_table)
        .filter(|table| !table.is_empty())
        .ok_or("missing engine families")?;
    if text(&vocabulary, "schema")? != "shinki.emu.engine_families.v1"
        || vocabulary.as_table().map(|table| table.len()) != Some(2)
    {
        return Err("unsupported engine vocabulary".into());
    }
    for core in array(&cores, "cores")? {
        let logical = core
            .get("logical_cores")
            .map(|_| array(core, "logical_cores"))
            .transpose()?;
        for row in std::iter::once(core).chain(logical.into_iter().flatten()) {
            let id = text(row, "family_id")?;
            if !table.contains_key(id) {
                return Err(format!("unknown engine family {id}"));
            }
        }
    }
    let mut output = String::from("static FAMILIES: &[(&str, &str)] = &[\n");
    for (id, label) in table {
        let label = label.as_str().filter(|label| {
            !label.trim().is_empty()
                && label.chars().count() <= 64
                && !label.chars().any(char::is_control)
        });
        match label {
            Some(label) if valid_family_id(id) => {
                writeln!(output, "    ({id:?}, {label:?}),").unwrap();
            }
            _ => return Err(format!("invalid engine family {id}")),
        }
    }
    output.push_str("];\n");
    Ok(output)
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
