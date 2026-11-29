//! Opt-in acceptance against private user-supplied input copies. No game starts.
use shinki_emu_patch::{PatchMode, PatchRequest, apply, apply_bound};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, atomic::AtomicBool},
};

fn copy_file(source: &Path, destination: &Path, relative: &Path) {
    let file = fs::canonicalize(source.join(relative)).unwrap();
    let root = fs::canonicalize(source).unwrap();
    assert!(
        file.starts_with(root),
        "private fixture input escapes its game root"
    );
    let target = destination.join(relative);
    fs::create_dir_all(target.parent().unwrap()).unwrap();
    fs::copy(file, target).unwrap();
}
fn copy_inputs(source: &Path, destination: &Path) {
    fs::create_dir_all(destination).unwrap();
    let fixed = [
        "Sakura.hcb",
        "patch.dat",
        "patch.bin",
        "filter.dll",
        "cursor1.ani",
        "cursor2.ani",
    ];
    for entry in fs::read_dir(source).unwrap() {
        let entry = entry.unwrap();
        if !entry.file_type().unwrap().is_file() {
            continue;
        }
        let name = entry.file_name().into_string().unwrap();
        let lower = name.to_ascii_lowercase();
        if fixed.contains(&name.as_str())
            || lower.ends_with(".bin")
            || [".ttf", ".otf", ".ttc"]
                .iter()
                .any(|suffix| lower.ends_with(suffix))
        {
            copy_file(source, destination, Path::new(&name));
        }
    }
    for path in [
        "movie/01.wmv",
        "movie/02.wmv",
        "subtitle/vd1.ass",
        "subtitle/vd2.ass",
        "subtitle/ed1.ass",
        "subtitle/ed2.ass",
        "subtitle/fonts/AaGuiqi.ttf",
        "subtitle/fonts/HanaMinA.ttf",
        "subtitle/fonts/RyuminPro-Light.otf",
        "subtitle/fonts/Yu-MinCho-Light.ttf",
        "game/script_version.txt",
        "game/audio.rpa",
        "game/code.rpa",
        "game/font.rpa",
        "game/gui.rpa",
        "game/image.rpa",
        "game/movie.rpa",
        "game/patch.rpa",
    ] {
        if source.join(path).is_file() {
            copy_file(source, destination, Path::new(path));
        }
    }
}

fn convert_game_copy(id: &str) {
    let input =
        PathBuf::from(std::env::var_os("SHINKI_PATCH_PRIVATE_INPUTS").expect("private input map"));
    let inputs: BTreeMap<String, PathBuf> =
        serde_json::from_slice(&fs::read(input).unwrap()).unwrap();
    let metadata = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../Metadata");
    let fixture = tempfile::tempdir().unwrap();
    let entry: shinki_emu_metadata::PatchCatalogEntry = serde_json::from_slice(
        &fs::read(metadata.join(format!("patches/entries/{id}.json"))).unwrap(),
    )
    .unwrap();
    entry.validate().unwrap();
    let game = fixture.path().join(id).join("source");
    copy_inputs(&inputs[id], &game);
    for catalog in [false, true] {
        let output = fixture.path().join(id).join(if catalog {
            "catalog-output"
        } else {
            "local-output"
        });
        let request = PatchRequest {
            script: metadata.join("patches").join(&entry.recipe.script),
            source: game.clone(),
            patch: game.clone(),
            mode: PatchMode::NewDirectory {
                output: output.clone(),
            },
        };
        let cancelled = Arc::new(AtomicBool::new(false));
        println!(
            "Starting private copied conversion: {id}, source={}",
            if catalog { "catalog" } else { "local" }
        );
        let result = if catalog {
            apply_bound(
                request,
                &entry.releases,
                Some(&entry.downloads),
                cancelled,
                |_| {},
            )
        } else {
            apply(request, cancelled, |_| {})
        }
        .unwrap_or_else(|error| {
            panic!(
                "{id} {}: {error}",
                if catalog { "catalog" } else { "local" }
            )
        });
        assert_eq!(result.profile.plugin_id, entry.emulators[0]);
        assert!(
            !result
                .profile
                .configuration
                .contains_key("translation_table")
        );
        assert!(
            !result
                .profile
                .configuration
                .contains_key("translation_mode")
        );
        assert!(result.output.join("shinki-patch-result.json").is_file());
        assert!(!result.output.join("save").exists());
        assert!(!result.output.join("savedata").exists());
        println!(
            "Private copied input converted: {id}, source={}, release={}",
            if catalog { "catalog" } else { "local" },
            entry.releases[0].release_id
        );
        fs::remove_dir_all(output).unwrap();
    }
}

macro_rules! private_copy_case {
    ($name:ident, $id:literal) => {
        #[test]
        #[ignore = "requires SHINKI_PATCH_PRIVATE_INPUTS; operates only on copied game data"]
        fn $name() {
            convert_game_copy($id);
        }
    };
}
private_copy_case!(fvp_sakura_catalog_and_local, "fvp-sakura-cn");
private_copy_case!(renpy_himanatsu_catalog_and_local, "renpy-himanatsu");
