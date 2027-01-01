#[cfg(any(
    windows,
    target_os = "macos",
    all(target_os = "linux", not(target_env = "ohos"))
))]
#[path = "psp_iso.rs"]
mod psp_iso;

use super::*;
use shinki_emu_manager_ui_slint::tr;

pub(super) fn install<C: ManagerController>(wiring: &Wiring<C>) {
    let Some(window) = wiring.window.upgrade() else {
        return;
    };
    install_library(wiring, &window);
    install_selection(wiring, &window);
    install_game_settings(wiring, &window);
    install_patch(wiring, &window);
    let w = wiring.clone();
    shinki_emu_manager_domain::commands::bind_logs(&window, move |core| {
        let Some(window) = w.window.upgrade() else {
            return;
        };
        match w.controller.borrow().log_text(core.as_str()) {
            Ok((text, count)) => {
                let logs = window.global::<Logs>();
                logs.set_text(if count == 0 {
                    tr!("暂无相关日志").into()
                } else {
                    text.into()
                });
                logs.set_count(i32::try_from(count).unwrap_or(i32::MAX));
            }
            Err(error) => {
                let logs = window.global::<Logs>();
                logs.set_text(describe_error(&error).title.into());
                logs.set_count(0);
                report_error(&window, &error);
            }
        }
    });
}

fn install_library<C: ManagerController>(
    wiring: &Wiring<C>,
    window: &shinki_emu_manager_ui_slint::ManagerWindow,
) {
    {
        use shinki_emu_manager_domain::commands::{LibraryAction, bind_library};
        let w = wiring.clone();
        bind_library(window, move |action| match action {
            LibraryAction::Prepare => w.run(|c| c.refresh_library()),
            LibraryAction::CancelPrepare => w.run(|c| c.cancel_library_scan()),
            LibraryAction::AddDirectory => {
                let w = w.clone();
                platform::pick_library_folder(
                    tr!("选择游戏目录"),
                    Box::new(move |picked| w.run(|c| c.add_game_directory(&picked?))),
                );
            }
            LibraryAction::Search(query) => w.run(|c| c.search(query.as_str())),
            LibraryAction::SetSort(mode) => w.run(|c| c.set_library_sort(mode.as_str())),
            LibraryAction::SetCompatFilter(filter) => {
                w.run(|c| c.set_compatibility_filter(filter.as_str()))
            }
            LibraryAction::SetEngineFilter(filter) => {
                w.run(|c| c.set_engine_filter(filter.as_str()))
            }
            LibraryAction::SetPlayabilityFilter(filter) => {
                w.run(|c| c.set_playability_filter(filter.as_str()))
            }
            LibraryAction::SetMetadataFilter(filter) => {
                w.run(|c| c.set_metadata_filter(filter.as_str()))
            }
            LibraryAction::SetPlayStatusFilter(filter) => {
                w.run(|c| c.set_play_status_filter(filter.as_str()))
            }
            LibraryAction::ResetFilters => w.run(|c| c.reset_library_filters()),
            LibraryAction::Select(game_id) => w.run(|c| c.select_case(game_id.as_str())),
            LibraryAction::OpenGameSettings(game_id) => w.run(|c| c.select_case(game_id.as_str())),
            LibraryAction::Remove(game_id) => w.run(|c| c.remove_from_library(game_id.as_str())),
        });
    }
    let library = window.global::<Library>();
    library.set_optical_available(platform::OPTICAL_VOLUMES_SUPPORTED);
    #[cfg(any(
        windows,
        target_os = "macos",
        all(target_os = "linux", not(target_env = "ohos"))
    ))]
    optical::install(wiring, &library);
    let w = wiring.clone();
    shinki_emu_manager_domain::commands::bind_folder(window, move |game_id| {
        let Some(window) = w.window.upgrade() else {
            return;
        };
        let result = w
            .controller
            .borrow()
            .game_location(game_id.as_str())
            .and_then(|location| platform::open_path(&location));
        if let Err(error) = result {
            report_error(&window, &error);
        }
    });
}

/// 打开光驱: list mounted data discs off the UI thread, import the only one,
/// or let the user pick one when several are mounted.
#[cfg(any(
    windows,
    target_os = "macos",
    all(target_os = "linux", not(target_env = "ohos"))
))]
mod optical {
    use super::*;
    use std::{cell::RefCell, rc::Rc};

    type Listed = Box<dyn FnOnce(Result<Vec<platform::OpticalVolume>, String>)>;

    /// The discs behind `Library.optical-choices`. `import-optical(index)`
    /// only indexes this snapshot; closing the dialog or a new listing
    /// replaces it, so a stale row never imports another disc's root.
    type Snapshot = Rc<RefCell<Vec<platform::OpticalVolume>>>;

    thread_local! {
        // Slint event-loop thread only: a listing starts there and its worker
        // delivers the result there through `slint::invoke_from_event_loop`.
        static LISTED: RefCell<Option<Listed>> = const { RefCell::new(None) };
    }

    pub(super) fn install<C: ManagerController>(wiring: &Wiring<C>, library: &Library<'_>) {
        let w = wiring.clone();
        library.on_import_psp_iso(move || {
            let Some(window) = w.window.upgrade() else {
                return;
            };
            let Some(source) = rfd::FileDialog::new()
                .set_title(tr!("导入 PSP ISO"))
                .add_filter("PSP ISO", &["iso", "ISO"])
                .pick_file()
            else {
                return;
            };
            let Some(parent) = rfd::FileDialog::new()
                .set_title(tr!("选择解包位置（将新建游戏文件夹）"))
                .pick_folder()
            else {
                return;
            };
            let w = w.clone();
            let job = std::thread::Builder::new()
                .name("psp-iso".into())
                .spawn(move || psp_iso::extract(&source, &parent));
            let Ok(job) = job else {
                report_error(&window, &format!("PSP ISO: {}", job.unwrap_err()));
                return;
            };
            window.global::<Library>().set_importing_psp(true);
            wait_for_import(w, job);
        });
        let snapshot = Snapshot::default();
        let w = wiring.clone();
        let listed = snapshot.clone();
        library.on_open_optical(move || {
            let Some(window) = w.window.upgrade() else {
                return;
            };
            let library = window.global::<Library>();
            if library.get_optical_listing() {
                return;
            }
            show_choices(&library, &listed, Vec::new());
            let done_wiring = w.clone();
            let done_snapshot = listed.clone();
            LISTED.with(|slot| {
                *slot.borrow_mut() = Some(Box::new(move |result| {
                    finish(&done_wiring, &done_snapshot, result);
                }));
            });
            library.set_optical_listing(true);
            // Reading a volume label can wait for the drive to spin up.
            let spawned = std::thread::Builder::new()
                .name("manager-optical-volumes".into())
                .spawn(|| {
                    let result = platform::optical_volumes();
                    if let Err(error) = slint::invoke_from_event_loop(move || {
                        if let Some(done) = LISTED.with(|slot| slot.borrow_mut().take()) {
                            done(result);
                        }
                    }) {
                        tracing::warn!(
                            event = "shinki.emu.manager.optical_listing_dropped",
                            error = %error
                        );
                    }
                });
            if let Err(error) = spawned {
                LISTED.with(|slot| slot.borrow_mut().take());
                library.set_optical_listing(false);
                report_error(&window, &format!("SHINKI_EMU_OPTICAL_VOLUMES: {error}"));
            }
        });
        let w = wiring.clone();
        let picked = snapshot.clone();
        library.on_import_optical(move |index| {
            let Some(window) = w.window.upgrade() else {
                return;
            };
            let mut volumes = picked.take();
            show_choices(&window.global::<Library>(), &picked, Vec::new());
            let Some(index) = usize::try_from(index)
                .ok()
                .filter(|index| *index < volumes.len())
            else {
                return;
            };
            let volume = volumes.swap_remove(index);
            w.run(|c| c.add_optical_game_directory(volume));
        });
        let w = wiring.clone();
        library.on_close_optical(move || {
            if let Some(window) = w.window.upgrade() {
                show_choices(&window.global::<Library>(), &snapshot, Vec::new());
            }
        });
    }

    fn wait_for_import<C: ManagerController>(
        w: Wiring<C>,
        job: std::thread::JoinHandle<std::io::Result<std::path::PathBuf>>,
    ) {
        slint::Timer::single_shot(std::time::Duration::from_millis(100), move || {
            if !job.is_finished() {
                return wait_for_import(w, job);
            }
            if let Some(window) = w.window.upgrade() {
                window.global::<Library>().set_importing_psp(false);
                w.run(|c| {
                    let root = job
                        .join()
                        .map_err(|_| "PSP ISO")?
                        .map_err(|e| format!("PSP ISO: {e}"))?;
                    c.add_game_directory(&root)
                });
            }
        });
    }

    fn finish<C: ManagerController>(
        wiring: &Wiring<C>,
        snapshot: &Snapshot,
        result: Result<Vec<platform::OpticalVolume>, String>,
    ) {
        let Some(window) = wiring.window.upgrade() else {
            return;
        };
        let library = window.global::<Library>();
        library.set_optical_listing(false);
        match result {
            Err(error) => report_error(&window, &error),
            Ok(volumes) if volumes.is_empty() => {
                report_error(&window, "SHINKI_EMU_OPTICAL_NO_MEDIA");
            }
            Ok(mut volumes) if volumes.len() == 1 => {
                let volume = volumes.swap_remove(0);
                wiring.run(|c| c.add_optical_game_directory(volume));
            }
            Ok(volumes) => show_choices(&library, snapshot, volumes),
        }
    }

    fn show_choices(
        library: &Library<'_>,
        snapshot: &Snapshot,
        volumes: Vec<platform::OpticalVolume>,
    ) {
        let choices: Vec<shinki_emu_manager_ui_slint::Choice> = volumes
            .iter()
            .map(|volume| shinki_emu_manager_ui_slint::Choice {
                id: volume.root.display().to_string().into(),
                label: volume.label.as_deref().unwrap_or_default().into(),
            })
            .collect();
        library.set_optical_choices(slint::ModelRc::new(slint::VecModel::from(choices)));
        *snapshot.borrow_mut() = volumes;
    }
}

fn install_selection<C: ManagerController>(
    wiring: &Wiring<C>,
    window: &shinki_emu_manager_ui_slint::ManagerWindow,
) {
    let selection = window.global::<Selection>();
    let weak_window = window.as_weak();
    selection.on_report_compatibility(move |url| {
        if let Some(window) = weak_window.upgrade()
            && let Err(error) = platform::open_compatibility_report(url.as_str())
        {
            report_error(&window, &error);
        }
    });
    {
        use shinki_emu_manager_domain::commands::{SelectionAction, bind_selection};
        let w = wiring.clone();
        bind_selection(window, move |action| match action {
            SelectionAction::ChooseEmulator(plugin_id) => {
                let Some(window) = w.window.upgrade() else {
                    return;
                };
                let game_id = window.global::<Selection>().get_game().id;
                w.run(|c| c.set_game_emulator(game_id.as_str(), plugin_id.as_str()));
            }
            SelectionAction::PinRelease(release_id) => {
                w.run(|c| c.pin_release(release_id.as_str()))
            }
            SelectionAction::FetchReleases => w.run(|c| c.fetch_releases()),
            SelectionAction::SearchMetadata(query) => w.run(|c| c.search_metadata(query.as_str())),
            SelectionAction::AcceptMatch(candidate) => {
                w.run(|c| c.accept_match(candidate.as_str()))
            }
            SelectionAction::RefreshMetadata => w.run(|c| c.refresh_metadata()),
            SelectionAction::UnlinkMetadata => w.run(|c| c.unlink_identity()),
        });
    }
    let w = wiring.clone();
    use shinki_emu_manager_domain::commands::{CollectionAction, bind_collection};
    bind_collection(window, move |CollectionAction::Sync(progress)| {
        w.run(|c| {
            c.update_bangumi_play_status(
                progress.status.as_str(),
                progress.rating,
                progress.note.as_str(),
            )
        })
    });
}

fn game_id(
    window: &slint::Weak<shinki_emu_manager_ui_slint::ManagerWindow>,
) -> Option<slint::SharedString> {
    window
        .upgrade()
        .map(|window| window.global::<GameSettings>().get_game_id())
}

fn install_game_settings<C: ManagerController>(
    wiring: &Wiring<C>,
    window: &shinki_emu_manager_ui_slint::ManagerWindow,
) {
    {
        use shinki_emu_manager_domain::commands::{GameSettingsAction, bind_game_settings};
        let w = wiring.clone();
        bind_game_settings(window, move |action| match action {
            GameSettingsAction::SetEmulator(plugin_id) => {
                if let Some(game) = game_id(&w.window) {
                    w.run(|c| c.set_game_emulator(game.as_str(), plugin_id.as_str()));
                }
            }
            GameSettingsAction::SetRender(mode, width, height) => {
                let Some(game) = game_id(&w.window) else {
                    return;
                };
                w.run_field(FieldScope::GameRender, "", |c| {
                    let preference = render_choice(mode.as_str(), width, height)?;
                    c.set_render_preference(game.as_str(), preference)
                });
            }
            GameSettingsAction::FieldChanged(key, value) => {
                if let Some(game) = game_id(&w.window) {
                    w.run_field(FieldScope::Game, key.as_str(), |c| {
                        c.set_game_config(game.as_str(), key.as_str(), value.as_str())
                    });
                }
            }
            GameSettingsAction::ResetField(key) => {
                if let Some(game) = game_id(&w.window) {
                    w.run_field(FieldScope::Game, key.as_str(), |c| {
                        c.reset_game_config(game.as_str(), key.as_str())
                    });
                }
            }
            GameSettingsAction::PickPath(key) => {
                let Some(game) = game_id(&w.window) else {
                    return;
                };
                pick_config_path(&w, game.as_str(), key.as_str(), None);
            }
            GameSettingsAction::ApplyRecommended => {
                if let Some(game) = game_id(&w.window) {
                    w.run(|c| c.apply_recommended_config(game.as_str()));
                }
            }
            GameSettingsAction::SetInputOverride(enabled) => {
                if let Some(game) = game_id(&w.window) {
                    w.run_mapping(|c| c.set_game_input_override(game.as_str(), enabled));
                }
            }
        });
    }
    let w = wiring.clone();
    shinki_emu_manager_domain::commands::bind_close_settings(window, move || {
        w.run(|c| c.cancel_key_capture())
    });
    let w = wiring.clone();
    shinki_emu_manager_domain::commands::bind_prepare_configuration(window, move || {
        if let Some(game) = game_id(&w.window) {
            w.run(|c| c.prepare_game_configuration(game.as_str()));
        }
    });
}

fn install_patch<C: ManagerController>(
    wiring: &Wiring<C>,
    window: &shinki_emu_manager_ui_slint::ManagerWindow,
) {
    use shinki_emu_manager_domain::commands::{PatchAction::*, bind_patch};
    // Native-only: the browser cannot write to a local game directory.
    let w = wiring.clone();
    window
        .global::<shinki_emu_manager_ui_slint::Patch>()
        .on_install_game_config(move |game_id, path, digest| {
            w.run(|c| c.install_game_config(game_id.as_str(), path.as_str(), digest.as_str()))
        });
    let w = wiring.clone();
    bind_patch(window, move |event| match event {
        Search(query) => w.run(|c| c.search_patch_games(query.as_str())),
        Filter(filter) => w.run(|c| c.set_patch_link_filter(filter.as_str())),
        Game(game_id) => w.run(|c| c.select_patch_game(game_id.as_str())),
        Recipe(id) => w.run(|c| c.select_patch_recipe(id.as_str())),
        Script => {
            let w = w.clone();
            platform::pick_file(
                tr!("选择本地补丁（.luau 或 .zip）"),
                &[platform::FileFilter {
                    label: tr!("Luau 补丁"),
                    extensions: &["luau", "zip"],
                }],
                Box::new(move |picked| w.run(|c| c.set_patch_script(&picked?))),
            );
        }
        Directory(kind) => {
            let w = w.clone();
            let output = kind == "output";
            let done: platform::PickDone =
                Box::new(move |picked| w.run(|c| c.set_patch_directory(kind.as_str(), &picked?)));
            if output {
                // The native folder UI selects the parent. The proposed child is
                // shown in output_directory and created by the patch transaction.
                platform::pick_new_directory(
                    tr!("选择输出位置（将在其中新建转换目录）"),
                    "localized-output",
                    done,
                );
            } else {
                platform::pick_folder(tr!("选择补丁输入目录"), done);
            }
        }
        InPlace(in_place) => w.run(|c| c.set_patch_mode(in_place)),
        Restore => w.run(|c| c.restore_patch()),
        Start => w.run(|c| c.start_patch()),
        Cancel => w.run(|c| c.cancel_file_patch()),
        Open => {
            let result = w.controller.borrow_mut().open_patch_output();
            let opened = result.is_ok();
            w.show(result);
            if let (true, Some(window)) = (opened, w.window.upgrade()) {
                window.global::<App>().set_page("library".into());
                window.global::<Library>().set_detail_open(true);
            }
        }
    });
}

/// `RenderPicker` choice plus custom size; negative sizes are invalid.
pub(super) fn render_choice(
    mode: &str,
    width: i32,
    height: i32,
) -> Result<Option<shinki_emu_manager_core::RenderPreference>, String> {
    let size = |value: i32| {
        u32::try_from(value).map_err(|_| "SHINKI_EMU_RENDER_PREFERENCE_INVALID".to_owned())
    };
    shinki_emu_manager_core::RenderPreference::from_choice(mode, size(width)?, size(height)?)
}

pub(super) fn pick_config_path<C: ManagerController>(
    w: &Wiring<C>,
    game_id: &str,
    key: &str,
    plugin: Option<slint::SharedString>,
) {
    let scope = if plugin.is_some() {
        FieldScope::EmulatorDefault
    } else {
        FieldScope::Game
    };
    let request = w.controller.borrow().config_path_pick(game_id, key);
    let request = match request {
        Ok(request) => request,
        Err(error) => return w.run_field(scope, key, |_| Err(error)),
    };
    let w = w.clone();
    let game_id = game_id.to_owned();
    let key = key.to_owned();
    let done: platform::PickDone = Box::new(move |picked| {
        if let Some(plugin) = plugin
            && !w
                .window
                .upgrade()
                .is_some_and(|window| window.global::<Cores>().get_default_plugin() == plugin)
        {
            return;
        }
        w.run_field(scope, &key, |c| c.set_config_path(&game_id, &key, &picked?));
    });
    if request.directory {
        platform::pick_folder(&request.title, done);
    } else if let Some(filter) = request.filter {
        let extensions: Vec<_> = filter.extensions.iter().map(String::as_str).collect();
        platform::pick_file(
            &request.title,
            &[platform::FileFilter {
                label: &filter.label,
                extensions: &extensions,
            }],
            done,
        );
    } else {
        platform::pick_file(&request.title, &[], done);
    }
}
