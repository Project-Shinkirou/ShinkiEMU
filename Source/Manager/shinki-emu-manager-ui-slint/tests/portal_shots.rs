mod common;

use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use shinki_emu_manager_ui_slint::{
    App, ChoiceViewModel, CoreViewModel, CoresViewModel, GameCardViewModel, Library,
    LibraryViewModel, ManagerViewModel, MaterialWindowAdapter, Patch, PatchGameViewModel,
    PatchViewModel, SlintManagerAdapter, i18n,
};
use slint::{
    ComponentHandle, LogicalSize, Model, PhysicalSize, Rgb8Pixel,
    platform::{
        WindowEvent,
        software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
    },
};

struct Entry {
    id: String,
    family_id: String,
    subtitle: String,
    compat: String,
    missing_core: bool,
    cover_path: String,
    title_zh: String,
    title_en: String,
    title_ja: String,
}

fn load_manifest(path: &Path) -> Vec<Entry> {
    let text = fs::read_to_string(path).expect("read manifest.tsv");
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let cols: Vec<&str> = line.split('\t').collect();
            assert_eq!(cols.len(), 9, "bad manifest row: {line}");
            Entry {
                id: cols[0].into(),
                family_id: cols[1].into(),
                subtitle: cols[2].into(),
                compat: cols[3].into(),
                missing_core: cols[4] == "1",
                cover_path: cols[5].into(),
                title_zh: cols[6].into(),
                title_en: cols[7].into(),
                title_ja: cols[8].into(),
            }
        })
        .collect()
}

fn resize_with_scale(
    software: &MinimalSoftwareWindow,
    phys_w: u32,
    phys_h: u32,
    scale_factor: f32,
) {
    software.set_size(PhysicalSize::new(phys_w, phys_h));
    software.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor });
    software.dispatch_event(WindowEvent::Resized {
        size: LogicalSize::new(phys_w as f32 / scale_factor, phys_h as f32 / scale_factor),
    });
}

fn render_until_covers_ready(
    software: &MinimalSoftwareWindow,
    adapter: &SlintManagerAdapter,
    page: &str,
    phys_w: u32,
    phys_h: u32,
    scale_factor: f32,
    expected_covers: usize,
) -> Vec<u8> {
    resize_with_scale(software, phys_w, phys_h, scale_factor);
    let mut pixels = vec![Rgb8Pixel::default(); (phys_w * phys_h) as usize];
    let deadline = Instant::now() + Duration::from_secs(12);
    let mut stable_frames = 0usize;
    loop {
        common::run_jobs();
        slint::platform::update_timers_and_animations();
        software.request_redraw();
        software.draw_if_needed(|renderer| {
            renderer.render(&mut pixels, phys_w as usize);
        });
        common::run_jobs();
        let loaded = match page {
            "library" => {
                let games = adapter.window().global::<Library>().get_games();
                (0..games.row_count())
                    .filter(|&i| games.row_data(i).is_some_and(|g| g.cover.size().width > 0))
                    .count()
            }
            "patch" => {
                let games = adapter.window().global::<Patch>().get_games();
                (0..games.row_count())
                    .filter(|&i| games.row_data(i).is_some_and(|g| g.cover.size().width > 0))
                    .count()
            }
            _ => expected_covers,
        };
        if loaded >= expected_covers && common::jobs_empty() {
            stable_frames += 1;
            if stable_frames >= 3 {
                break;
            }
        } else {
            stable_frames = 0;
        }
        if Instant::now() >= deadline {
            eprintln!("WARN: cover wait timeout on {page}: loaded={loaded}/{expected_covers}");
            break;
        }
        std::thread::sleep(Duration::from_millis(12));
    }
    pixels.iter().flat_map(|p| [p.r, p.g, p.b]).collect()
}

fn build_cores() -> CoresViewModel {
    let installed = |id: &str, name: &str, engine_id: &str, engine: &str, version: &str, update: &str| CoreViewModel {
        id: id.into(),
        stem: id.into(),
        name: name.into(),
        engine_id: engine_id.into(),
        engine_ids: vec![engine_id.into()],
        engine: engine.into(),
        version: version.into(),
        state: "installed".into(),
        source: "official".into(),
        origin_kind: "official".into(),
        origin_id: "official".into(),
        removable: true,
        update_version: update.into(),
        ..CoreViewModel::default()
    };
    let available = |id: &str, name: &str, engine_id: &str, engine: &str, version: &str| CoreViewModel {
        id: id.into(),
        name: name.into(),
        engine_id: engine_id.into(),
        engine_ids: vec![engine_id.into()],
        engine: engine.into(),
        version: version.into(),
        state: "available".into(),
        source: "official".into(),
        origin_kind: "official".into(),
        origin_id: "official".into(),
        ..CoreViewModel::default()
    };
    CoresViewModel {
        items: vec![
            installed("ethornell-rs", "ethornell-rs", "ethornell", "BGI/Ethornell", "0.2.0", "0.2.1"),
            installed("CrySirror", "CrySirror", "siglus", "SiglusEngine / RealLive / QLIE / CatSystem2 / Majiro +28", "0.2.0-shinki-4", ""),
            installed("shinki.emu.musica", "Shinki Musica", "musica", "Musica", "0.2.0", ""),
            installed("shinki.emu.cmvs", "Shinki CMVS", "cmvs", "CMVS", "0.2.0", ""),
            installed("shinki.emu.adv32", "Shinki ADV32", "adv32", "adv32", "0.1.0-beta.2", ""),
            installed("shinki.emu.lucifen", "Shinki Lucifen", "lucifen", "Lucifen", "0.1.2", ""),
            installed("art3m1s-core", "art3m1s-core", "artemis", "Artemis Engine", "0.2.0", ""),
            installed("rfvp", "RFVP", "fvp", "FVP", "0.2.0", ""),
            installed("siglus_rs", "siglus_rs", "siglus", "SiglusEngine", "0.2.0", ""),
            installed("kirikiroid2-web", "KiriKiri2", "krkr", "KiriKiri", "0.2.0", ""),
            installed("sena-rs", "Sena", "softpal", "Softpal ADV System", "0.2.0", ""),
            available("impacto", "Impacto", "mages", "MAGES. Engine", "0.10.8-shinki-4"),
            available("renpy", "Ren'Py", "renpy", "Ren'Py", "8.5.3-shinki-2"),
            available("whitealbum2-Android", "White Album 2", "leaf", "Leaf", "0.1.0-shinki-2"),
        ],
        engines: vec![
            ChoiceViewModel { id: "ethornell".into(), label: "BGI/Ethornell".into() },
            ChoiceViewModel { id: "artemis".into(), label: "Artemis Engine".into() },
            ChoiceViewModel { id: "siglus".into(), label: "SiglusEngine".into() },
            ChoiceViewModel { id: "fvp".into(), label: "FVP".into() },
            ChoiceViewModel { id: "musica".into(), label: "Musica".into() },
            ChoiceViewModel { id: "cmvs".into(), label: "CMVS".into() },
            ChoiceViewModel { id: "krkr".into(), label: "KiriKiri".into() },
            ChoiceViewModel { id: "lucifen".into(), label: "Lucifen".into() },
        ],
        updates_available: 1,
        update_all_count: 1,
        online_downloads: true,
        local_install: true,
        ..CoresViewModel::default()
    }
}

fn build_model(entries: &[Entry], language: &str, theme: &str) -> ManagerViewModel {
    let title_for = |e: &Entry| match language {
        "zh-CN" => e.title_zh.clone(),
        "ja" => e.title_ja.clone(),
        _ => e.title_en.clone(),
    };
    let games: Vec<GameCardViewModel> = entries
        .iter()
        .map(|e| GameCardViewModel {
            id: e.id.clone(),
            title: title_for(e),
            subtitle: e.subtitle.clone(),
            cover_uri: e.cover_path.clone(),
            missing_core: e.missing_core,
            ready: !e.missing_core,
            compat: e.compat.clone(),
            ..GameCardViewModel::default()
        })
        .collect();
    let patch_games: Vec<PatchGameViewModel> = entries
        .iter()
        .take(12)
        .map(|e| PatchGameViewModel {
            id: e.id.clone(),
            title: title_for(e),
            subtitle: e.subtitle.clone(),
            cover_uri: e.cover_path.clone(),
            linked: true,
        })
        .collect();
    let engine_choices: Vec<ChoiceViewModel> = entries
        .iter()
        .map(|e| ChoiceViewModel {
            id: e.family_id.clone(),
            label: e.subtitle.split(" · ").next().unwrap_or(&e.subtitle).into(),
        })
        .collect();

    let mut model = ManagerViewModel::default();
    model.app.version = "0.3.0".into();
    model.app.build = "600b325f".into();
    model.app.appearance.theme_mode = theme.into();
    model.app.appearance.language = language.into();
    model.app.appearance.reduce_motion = true;
    model.app.appearance.cover_badges = true;
    model.app.appearance.cover_size = "medium".into();
    model.app.appearance.density = "comfortable".into();
    model.library = LibraryViewModel {
        total_count: games.len() as i32,
        games,
        engine_choices,
        prepare_state: "ready".into(),
        can_refresh: true,
        ..LibraryViewModel::default()
    };
    model.patch = PatchViewModel {
        total_games: entries.len() as i32,
        games: patch_games,
        ..PatchViewModel::default()
    };
    model.cores = build_cores();
    model
}

#[test]
#[ignore = "Manual real-UI screenshot generator for ShinkiEMU portal and release showcase"]
fn render_portal_screenshots() {
    let manifest_path = PathBuf::from(
        std::env::var("SHINKI_SHOTS_MANIFEST")
            .unwrap_or_else(|_| r"d:\Workspace\ShinkiEMU\.work\shot-covers\manifest.tsv".into()),
    );
    let out_dir = PathBuf::from(
        std::env::var("SHINKI_SHOTS_OUT")
            .unwrap_or_else(|_| r"d:\Workspace\ShinkiEMU\.work\shot-renders".into()),
    );
    fs::create_dir_all(&out_dir).expect("create shot output dir");

    let entries = load_manifest(&manifest_path);
    let software = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    let (_clock, _urls) =
        common::SoftwarePlatform::install_with(software.clone(), Some(Instant::now()), true);

    let adapter = SlintManagerAdapter::new().expect("adapter");
    let window = adapter.window();
    window.show().expect("show");
    window.global::<Library>().set_cover_loading(true);

    // Mainstream resolutions:
    // - Desktop: 1920x1080 (16:9 @ 1.0x -> 9x3 full grid showing all 27 engines)
    // - Phone:   780x1688 (390x844 @ 2.0x -> modern mainstream 19.5:9 smartphone)
    let devices: &[(&str, u32, u32, f32, bool, usize, usize)] = &[
        ("desktop", 1920, 1080, 1.0, false, entries.len(), 10),
        ("phone", 780, 1688, 2.0, true, 6, 6),
    ];
    let pages: &[(&str, &str)] = &[
        ("library", "library"),
        ("cores", "cores"),
        ("patches", "patch"),
        ("settings", "settings"),
    ];
    let themes = ["dark", "light"];
    let languages = ["zh-CN", "en", "ja"];

    for &language in &languages {
        i18n::apply(language);
        for &theme in &themes {
            let model = build_model(&entries, language, theme);
            adapter.apply(&model);
            for &(device, w, h, scale, is_touch, lib_expect, patch_expect) in devices {
                window.global::<MaterialWindowAdapter>().set_touch(is_touch);
                window.global::<Library>().set_optical_available(!is_touch);
                for &(shot_id, page_id) in pages {
                    window.global::<App>().set_page(page_id.into());
                    let expected = match page_id {
                        "library" => lib_expect,
                        "patch" => patch_expect,
                        _ => 0,
                    };
                    let rgb = render_until_covers_ready(
                        &software, &adapter, page_id, w, h, scale, expected,
                    );
                    let path = out_dir.join(format!("{theme}_{shot_id}_{language}_{device}.png"));
                    image::save_buffer(&path, &rgb, w, h, image::ColorType::Rgb8)
                        .expect("save screenshot");
                    println!("RENDERED {}", path.display());
                }
            }
        }
    }
    window.hide().expect("hide");
}
