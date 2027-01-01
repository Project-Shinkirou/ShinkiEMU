//! Join Steam's completed local installations to VNDB via the store AppID.
//! Only the directory immediately below steamapps/common owns a manifest.
//! In particular, extra games bundled below it cannot inherit the parent's ID.
use std::{
    collections::BTreeMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
};

fn install(path: &Path) -> Option<(&Path, &str)> {
    let common = path.parent()?;
    let apps = common.parent()?;
    if !common.file_name()?.eq_ignore_ascii_case("common")
        || !apps.file_name()?.eq_ignore_ascii_case("steamapps")
    {
        return None;
    }
    Some((apps, path.file_name()?.to_str()?))
}

fn key(name: &str) -> String {
    if cfg!(windows) {
        name.to_ascii_lowercase()
    } else {
        name.to_owned()
    }
}

// Steam writes one key/value pair per line. Only AppState's own properties
// are relevant; ignore nested UserConfig and depot entries.
fn parse(text: &str, expected: u32) -> Option<String> {
    let mut lines = text
        .trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if expected == 0 || lines.next()? != "\"AppState\"" || lines.next()? != "{" {
        return None;
    }
    let (mut id, mut flags, mut dir) = (None, None, None);
    let mut depth = 1usize;
    for line in lines {
        match line {
            "{" => depth += 1,
            "}" => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    break;
                }
            }
            _ if depth == 1 => {
                let (field, rest) = line.strip_prefix('"')?.split_once('"')?;
                let slot = match field.to_ascii_lowercase().as_str() {
                    "appid" => &mut id,
                    "stateflags" => &mut flags,
                    "installdir" => &mut dir,
                    _ => continue,
                };
                let value = rest.trim().strip_prefix('"')?.strip_suffix('"')?;
                if value.is_empty() || value.contains('"') || slot.replace(value).is_some() {
                    return None;
                }
            }
            _ => {}
        }
    }
    if depth != 0 || id?.parse::<u32>().ok()? != expected || flags? != "4" {
        return None;
    }
    let name = dir?;
    (!name.contains(['/', '\\']) && !matches!(name, "." | "..")).then(|| key(name))
}

fn manifests(apps: &Path) -> BTreeMap<String, Option<u32>> {
    let mut ids = BTreeMap::new();
    let Ok(entries) = fs::read_dir(apps) else {
        return ids;
    };
    for entry in entries.flatten() {
        let filename = entry.file_name();
        let Some(id) = filename
            .to_str()
            .and_then(|s| s.strip_prefix("appmanifest_"))
            .and_then(|s| s.strip_suffix(".acf"))
            .and_then(|s| s.parse::<u32>().ok())
        else {
            continue;
        };
        if !entry.file_type().is_ok_and(|ft| ft.is_file()) {
            continue;
        }
        let mut text = String::new();
        if fs::File::open(entry.path())
            .and_then(|f| f.take(1_048_577).read_to_string(&mut text))
            .is_ok_and(|len| len <= 1_048_576)
            && let Some(name) = parse(&text, id)
        {
            ids.entry(name)
                .and_modify(|slot| *slot = None)
                .or_insert(Some(id));
        }
    }
    ids
}

/// Called on the probe worker. A library may contain hundreds of Steam
/// installations; enumerate each steamapps directory just once per scan.
pub(super) fn discover<'a>(paths: impl Iterator<Item = &'a Path>) -> BTreeMap<PathBuf, u32> {
    let mut libraries = BTreeMap::new();
    paths
        .filter_map(|path| {
            if !path.is_absolute() {
                return None;
            }
            let (apps, name) = install(path)?;
            let entries = libraries.entry(apps).or_insert_with(|| manifests(apps));
            let id = entries.get(&key(name)).copied().flatten()?;
            Some((path.to_owned(), id))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_direct_installed_game_gets_the_app_id() {
        let tmp = tempfile::tempdir().unwrap();
        let apps = tmp.path().join("steamapps");
        let game = apps.join("common").join("Example Game");
        let nested = game.join("Bonus");
        fs::create_dir_all(&nested).unwrap();
        let acf = |id, flags| {
            format!(
                "\"AppState\"\n{{\n\"appid\"\t\"{id}\"\n\"installdir\" \"Example Game\"\n\"StateFlags\" \"{flags}\"\n\"UserConfig\"\n{{\n\"appid\" \"111\"\n}}\n}}"
            )
        };
        fs::write(apps.join("appmanifest_42.acf"), acf(42, 4)).unwrap();
        let paths = [game.as_path(), nested.as_path()];
        assert_eq!(
            discover(paths.into_iter()),
            BTreeMap::from([(game.clone(), 42)])
        );
        assert_eq!(parse(&acf(42, 1026), 42), None);
        assert_eq!(parse(&acf(42, 4), 43), None);
        assert_eq!(parse(acf(42, 4).trim_end_matches('}'), 42), None);
        fs::write(apps.join("appmanifest_43.acf"), acf(43, 4)).unwrap();
        assert!(discover(paths.into_iter()).is_empty());
        assert!(install(&apps.join("downloading/42")).is_none());
    }
}
