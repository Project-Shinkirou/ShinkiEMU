use super::*;
use shinki_emu_manager_ui_slint::tr;

pub(super) fn install<C: ManagerController>(wiring: &Wiring<C>, restart: &std::rc::Rc<dyn Fn()>) {
    let Some(window) = wiring.window.upgrade() else {
        return;
    };
    if let Some(adapter) = wiring.adapter.upgrade() {
        let w = wiring.clone();
        adapter.set_on_self_update_action(move |action| w.run(|c| c.self_update_action(action)));
    }
    #[cfg(any(windows, target_os = "macos", all(target_os = "linux", not(target_env = "ohos"))))]
    assembly::install(wiring, &window);
    install_app(wiring, &window, restart);
    install_settings(wiring, &window);
    install_cores(wiring, &window);
    install_onboarding(wiring, &window);
}

fn install_app<C: ManagerController>(
    wiring: &Wiring<C>,
    window: &shinki_emu_manager_ui_slint::ManagerWindow,
    restart: &std::rc::Rc<dyn Fn()>,
) {
    let app = window.global::<App>();
    app.set_android_about(cfg!(target_os = "android"));
    install_about_licenses(window);
    #[cfg(target_os = "android")]
    {
        let w = wiring.clone();
        shinki_emu_manager_domain::commands::bind_log_export(window, move || {
            let Some(window) = w.window.upgrade() else {
                return;
            };
            let result = platform::android::share_diagnostic_log(
                w.controller.borrow().data_dir(),
                tr!("分享诊断日志"),
            );
            match result {
                Ok(true) => {}
                Ok(false) => {
                    let notices = window.global::<shinki_emu_manager_ui_slint::Notices>();
                    notices.set_snackbar_text(tr!("暂无可分享的诊断日志").into());
                    notices.set_snackbar_action(Default::default());
                    notices.set_snackbar_serial(notices.get_snackbar_serial().wrapping_add(1));
                }
                Err(error) => report_error(&window, &error),
            }
        });
    }
    let w = wiring.clone();
    shinki_emu_manager_domain::commands::bind_appearance(window, move |settings, _| {
        w.run(|c| c.set_appearance(settings));
    });
    let w = wiring.clone();
    shinki_emu_manager_domain::commands::bind_location(window, move |key| {
        let Some(window) = w.window.upgrade() else {
            return;
        };
        let path = match key.as_str() {
            "data" => Ok(w.controller.borrow().data_dir().to_owned()),
            "logs" => Ok(w.controller.borrow().data_dir().join("diagnostics")),
            "third-party-notices" => platform::bundled_resource_dir()
                .map(|dir| dir.join("THIRD_PARTY_NOTICES.md"))
                .ok_or_else(|| "SHINKI_EMU_OPEN_PATH_FAILED".to_owned()),
            _ => Err("SHINKI_EMU_OPEN_PATH_FAILED: unknown location".to_owned()),
        };
        if let Err(error) = path.and_then(|path| platform::open_path(&path)) {
            report_error(&window, &error);
        }
    });
    let restart_app = restart.clone();
    shinki_emu_manager_domain::commands::bind_restart(window, move || restart_app());

    {
        use shinki_emu_manager_domain::commands::{NetworkAction, bind_network};
        let w = wiring.clone();
        bind_network(window, move |action| match action {
            NetworkAction::SyncNow => w.run(|c| c.sync_metadata()),
        });
    }

    let w = wiring.clone();
    let restart_app = restart.clone();
    shinki_emu_manager_domain::commands::bind_snackbar(window, move || {
        let result = w.controller.borrow_mut().snackbar_action();
        match result {
            Ok(SnackbarOutcome::Model(model)) => w.show(Ok(*model)),
            Ok(SnackbarOutcome::Restart) => restart_app(),
            Ok(SnackbarOutcome::LibraryRoots) => {
                if let Some(window) = w.window.upgrade() {
                    let app = window.global::<App>();
                    app.set_settings_category("library-roots".into());
                    app.set_page("settings".into());
                }
            }
            Err(error) => w.show(Err(error)),
        }
    });
}

fn install_about_licenses(window: &shinki_emu_manager_ui_slint::ManagerWindow) {
    use shinki_emu_manager_domain::commands::{LicenseAction::*, bind_licenses};
    let files = std::rc::Rc::new(std::cell::RefCell::new(Vec::<std::path::PathBuf>::new()));
    let weak = window.as_weak();
    let selected_files = files.clone();
    bind_licenses(window, move |event| match event {
        List => {
            let Some(window) = weak.upgrade() else {
                return;
            };
            let mut paths = files.borrow_mut();
            paths.clear();
            let mut labels = Vec::new();
            if let Some(root) = platform::bundled_resource_dir() {
                collect_about_licenses(&root, &root.join("licenses"), &mut paths);
                paths.sort_unstable();
                let notices = root.join("THIRD_PARTY_NOTICES.md");
                if notices.is_file() {
                    paths.insert(0, notices);
                }
                labels.extend(paths.iter().filter_map(|path| {
                    let relative = path.strip_prefix(&root).ok()?;
                    let label = relative.strip_prefix("licenses").unwrap_or(relative);
                    Some(slint::SharedString::from(label.to_string_lossy().as_ref()))
                }));
            }
            window
                .global::<App>()
                .set_about_license_files(slint::ModelRc::new(slint::VecModel::from(labels)));
        }
        Read(index) => {
            let Some(window) = weak.upgrade() else {
                return;
            };
            let files = selected_files.borrow();
            let text = usize::try_from(index)
                .ok()
                .and_then(|index| files.get(index))
                .and_then(|path| std::fs::read(path).ok())
                .map(|bytes| slint::SharedString::from(String::from_utf8_lossy(&bytes).as_ref()))
                .unwrap_or_default();
            window.global::<App>().set_about_license_text(text);
        }
    });
}

fn collect_about_licenses(
    root: &std::path::Path,
    dir: &std::path::Path,
    files: &mut Vec<std::path::PathBuf>,
) {
    // Only real files/directories shipped under the license root. Do not
    // traverse links or accept a path from the UI.
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if kind.is_dir() {
            collect_about_licenses(root, &path, files);
        } else if kind.is_file() && path.starts_with(root) {
            files.push(path);
        }
    }
}

use shinki_emu_manager_domain::translation::translation_form;

fn install_settings<C: ManagerController>(
    wiring: &Wiring<C>,
    window: &shinki_emu_manager_ui_slint::ManagerWindow,
) {
    {
        use shinki_emu_manager_domain::commands::{SettingsAction, bind_settings};
        let w = wiring.clone();
        bind_settings(window, move |action| match action {
            SettingsAction::SetSensitiveCovers(enabled) => {
                w.run(|c| c.set_sensitive_covers(enabled))
            }
            SettingsAction::SetMetadataProvider(provider) => {
                w.run(|c| c.set_metadata_provider(provider.as_str()))
            }
            SettingsAction::SetGamepadEnabled(enabled) => {
                w.run_mapping(|c| c.set_gamepad_enabled(enabled))
            }
            SettingsAction::SetDeadzone(deadzone) => {
                w.run_mapping(|c| c.set_gamepad_deadzone(deadzone.as_str()))
            }
            SettingsAction::ResetBindings => w.run_mapping(|c| c.reset_gamepad_bindings()),
            SettingsAction::AddRoot => {
                let w = w.clone();
                platform::pick_library_folder(
                    tr!("添加库目录"),
                    Box::new(move |picked| w.run(|c| c.add_game_directory(&picked?))),
                );
            }
            SettingsAction::RemoveRoot(path) => w.run(|c| c.remove_library_root(path.as_str())),
            SettingsAction::RestoreGame(game_id) => w.run(|c| c.restore_game(game_id.as_str())),
            SettingsAction::DeleteExcludedGame(game_id) => {
                w.run(|c| c.delete_excluded_game(game_id.as_str()));
            }
        });
    }
    let settings = window.global::<Settings>();
    settings.set_rule_picker(true);
    let rules = wiring.clone();
    settings.on_set_rule(move |game, old, source, target| {
        rules.run_mapping(|c| c.edit_input_rule(game.as_str(), old.as_str(), source.as_str(), target.as_str()));
    });
    #[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
    if let Some(library) = wiring.controller.borrow_mut().graphics_library()
        && let Ok(exe) = std::env::current_exe()
        && let Some(path) = exe.to_str()
    {
        let (toml, json) = shinki_emu_headless::mcp::client_config(path);
        settings.set_mcp_toml(toml.into());
        settings.set_mcp_json(json.into());
        match crate::mcp_enabled(library) {
            Ok(enabled) => settings.set_mcp_enabled(enabled),
            Err(error) => report_error(window, &error),
        }
        let w = wiring.clone();
        settings.on_mcp_enabled_changed(move |enabled| {
            let Some(window) = w.window.upgrade() else { return };
            if let Some(library) = w.controller.borrow_mut().graphics_library() {
                match library.set_app_state(crate::MCP_ENABLED_KEY, &enabled) {
                    Ok(()) => window.global::<Settings>().set_mcp_enabled(enabled),
                    Err(error) => report_error(&window, &error.to_string()),
                }
            }
        });
    }
    #[cfg(target_os = "android")]
    {
        match platform::android::storage_access() {
            Ok((available, granted)) => {
                settings.set_android_storage_access_available(available);
                settings.set_android_storage_access_granted(granted);
            }
            Err(error) => {
                tracing::warn!(event = "shinki.emu.android.storage_access_unavailable", error = %error)
            }
        }
        let w = wiring.clone();
        settings.on_open_android_storage_access(move || {
            let weak = w.window.clone();
            let on_error = std::rc::Rc::new(move |error: String| {
                if let Some(window) = weak.upgrade() {
                    report_error(&window, &error);
                }
            });
            if let Err(error) = platform::android::open_storage_access(on_error) {
                w.show(Err(error));
            }
        });
    }
    use shinki_emu_manager_domain::commands::{ProviderAction::*, bind_providers};
    let w = wiring.clone();
    bind_providers(window, move |event| match event {
        Save(id, name, preset, form, secret) => w.run(|c| {
            c.save_translation_provider(&id, &name, &preset, &translation_form(&form), &secret)
        }),
        Test(id, form, secret) => {
            w.run(|c| c.test_translation_connection(&id, &translation_form(&form), &secret))
        }
        TestSample(id, form, secret) => {
            w.run(|c| c.test_translation_sample(&id, &translation_form(&form), &secret))
        }
        Activate(id) => w.run(|c| c.activate_translation_provider(&id)),
        Duplicate(id) => w.run(|c| c.duplicate_translation_provider(&id)),
        Delete(id) => w.run(|c| c.delete_translation_provider(&id)),
        Enabled(b) => w.run(|c| c.set_translation_enabled(b)),
        Token(token) => w.run(|c| c.save_bangumi_token(&token)),
        ClearToken => w.run(|c| c.clear_bangumi_token()),
    });
}

fn install_cores<C: ManagerController>(
    wiring: &Wiring<C>,
    window: &shinki_emu_manager_ui_slint::ManagerWindow,
) {
    {
        use shinki_emu_manager_domain::commands::{CoresAction, bind_cores};
        let w = wiring.clone();
        let default_plugin = |w: &Wiring<C>| {
            w.window
                .upgrade()
                .map(|window| window.global::<Cores>().get_default_plugin())
        };
        bind_cores(window, move |action| match action {
            CoresAction::InstallLocal => {
                let w = w.clone();
                platform::pick_file(
                    tr!("从本地安装核心"),
                    &[platform::FileFilter {
                        label: tr!("核心包"),
                        extensions: &["zip"],
                    }],
                    Box::new(move |picked| w.run(|c| c.install_core(&picked?))),
                );
            }
            CoresAction::InstallOnline(id, origin) => {
                w.run(|c| c.install_online_core(id.as_str(), origin.as_str()))
            }
            CoresAction::AddSource(url) => w.run(|c| c.add_core_source(url.as_str())),
            CoresAction::ToggleSource(id, enabled) => {
                w.run(|c| c.toggle_core_source(id.as_str(), enabled))
            }
            CoresAction::RemoveSource(id) => w.run(|c| c.remove_core_source(id.as_str())),
            CoresAction::RefreshSources => w.run(|c| c.refresh_core_sources()),
            CoresAction::ConfirmReplacement => {
                let result = w.controller.borrow_mut().confirm_core_replacement();
                if result.is_err() {
                    let model = w.controller.borrow_mut().model();
                    if model.is_ok() {
                        w.show(model);
                    }
                }
                w.show(result);
            }
            CoresAction::CancelReplacement => w.run(|c| c.cancel_core_replacement()),
            CoresAction::UpdateAll => w.run(|c| c.update_all_cores()),
            CoresAction::RetryFailed => w.run(|c| c.retry_failed_cores()),
            CoresAction::CancelDownload(plugin_id) => {
                w.run(|c| c.cancel_core_download(plugin_id.as_str()))
            }
            CoresAction::CancelAll => w.run(|c| c.cancel_core_batch()),
            CoresAction::DismissBatch => w.run(|c| c.dismiss_core_batch()),
            CoresAction::Uninstall(stem) => w.run(|c| c.uninstall_core(stem.as_str())),
            CoresAction::Diagnose(plugin_id) => w.run(|c| c.diagnose_core(plugin_id.as_str())),
            CoresAction::SelectDefaults(plugin_id) => {
                w.run(|c| c.select_emulator_defaults(plugin_id.as_str()))
            }
            CoresAction::DefaultFieldChanged(key, value) => {
                if let Some(plugin) = default_plugin(&w) {
                    w.run_field(FieldScope::EmulatorDefault, key.as_str(), |c| {
                        c.set_emulator_default(plugin.as_str(), key.as_str(), value.as_str())
                    });
                }
            }
            CoresAction::ResetDefaultField(key) => {
                if let Some(plugin) = default_plugin(&w) {
                    w.run_field(FieldScope::EmulatorDefault, key.as_str(), |c| {
                        c.reset_emulator_default(plugin.as_str(), key.as_str())
                    });
                }
            }
            CoresAction::SetDefaultRender(mode, width, height) => {
                let Some(plugin) = default_plugin(&w) else {
                    return;
                };
                w.run_field(FieldScope::DefaultRender, "", |c| {
                    let preference =
                        library_callbacks::render_choice(mode.as_str(), width, height)?
                            .unwrap_or(shinki_emu_manager_core::RenderPreference::Default);
                    c.set_emulator_render_default(plugin.as_str(), preference)
                });
            }
        });
    }

    let default_plugin = |w: &Wiring<C>| {
        w.window
            .upgrade()
            .map(|window| window.global::<Cores>().get_default_plugin())
    };
    let w = wiring.clone();
    shinki_emu_manager_domain::commands::bind_default_path(window, move |key| {
        if let Some(plugin) = default_plugin(&w) {
            library_callbacks::pick_config_path(&w, "", key.as_str(), Some(plugin));
        }
    });
}

fn install_onboarding<C: ManagerController>(
    wiring: &Wiring<C>,
    window: &shinki_emu_manager_ui_slint::ManagerWindow,
) {
    {
        use shinki_emu_manager_domain::commands::{OnboardingAction, bind_onboarding};
        let w = wiring.clone();
        bind_onboarding(window, move |action| match action {
            OnboardingAction::AddRoot => {
                let w = w.clone();
                platform::pick_library_folder(
                    tr!("添加库目录"),
                    Box::new(move |picked| w.run(|c| c.add_game_directory(&picked?))),
                );
            }
            OnboardingAction::RemoveRoot(path) => w.run(|c| c.remove_library_root(path.as_str())),
            OnboardingAction::Finish => {
                let result = w.controller.borrow_mut().finish_onboarding();
                let finished = result.is_ok();
                w.show(result);
                if finished && let Some(window) = w.window.upgrade() {
                    window.global::<App>().set_page("library".into());
                }
            }
        });
    }
}
