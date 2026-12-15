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
    install_app(wiring, &window, restart);
    install_settings(wiring, &window);
    install_cores(wiring, &window, restart);
    install_onboarding(wiring, &window);
}

fn install_app<C: ManagerController>(
    wiring: &Wiring<C>,
    window: &shinki_emu_manager_ui_slint::ManagerWindow,
    restart: &std::rc::Rc<dyn Fn()>,
) {
    let app = window.global::<App>();
    use shinki_emu_manager_ui_slint::CaptionPreferences;
    let path = wiring.controller.borrow().data_dir().join("captions.json");
    if let Ok(raw) = std::fs::read(&path)
        && let Ok(style) = serde_json::from_slice::<CaptionPreferences>(&raw)
    {
        style.apply(&app);
    }
    let weak = window.as_weak();
    app.on_save_captions(move || {
        let Some(window) = weak.upgrade() else { return };
        let style = CaptionPreferences::read(&window.global::<App>());
        let save = || -> std::io::Result<()> {
            let temp = path.with_extension("json.tmp");
            std::fs::write(&temp, serde_json::to_vec(&style)?)?;
            std::fs::rename(temp, &path)
        };
        if let Err(error) = save() {
            report_error(&window, &error.to_string());
        }
    });
    app.set_android_about(cfg!(target_os = "android"));
    install_about_licenses(window);
    #[cfg(target_os = "android")]
    {
        let w = wiring.clone();
        app.on_share_diagnostic_log(move || {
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
                    let notices = window.global::<Notices>();
                    notices.set_snackbar_text(tr!("暂无可分享的诊断日志").into());
                    notices.set_snackbar_action(Default::default());
                    notices.set_snackbar_serial(notices.get_snackbar_serial().wrapping_add(1));
                }
                Err(error) => report_error(&window, &error),
            }
        });
    }
    let w = wiring.clone();
    app.on_appearance_changed(move |appearance| {
        let settings = shinki_emu_manager_core::AppearanceSettings {
            theme_mode: appearance.theme_mode.to_string(),
            density: appearance.density.to_string(),
            cover_size: appearance.cover_size.to_string(),
            view_mode: appearance.view_mode.to_string(),
            reduce_motion: appearance.reduce_motion,
            cover_badges: appearance.cover_badges,
            language: appearance.language.to_string(),
        };
        w.run(|c| c.set_appearance(settings));
    });
    let w = wiring.clone();
    app.on_open_path(move |key| {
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
    app.on_restart(move || restart_app());

    let network = window.global::<Network>();
    let w = wiring.clone();
    network.on_sync_now(move || w.run(|c| c.sync_metadata()));

    let w = wiring.clone();
    let restart_app = restart.clone();
    window
        .global::<Notices>()
        .on_snackbar_action_clicked(move || {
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
    let app = window.global::<App>();
    let files = std::rc::Rc::new(std::cell::RefCell::new(Vec::<std::path::PathBuf>::new()));
    let weak = window.as_weak();
    let selected_files = files.clone();
    app.on_load_about_licenses(move || {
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
    });

    let weak = window.as_weak();
    app.on_read_about_license(move |index| {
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

fn translation_form(
    form: &shinki_emu_manager_ui_slint::TranslationForm,
) -> shinki_emu_manager_ui_slint::TranslationFormViewModel {
    shinki_emu_manager_ui_slint::TranslationFormViewModel {
        provider: form.provider.to_string(),
        base_url: form.base_url.to_string(),
        openai_api: form.openai_api.to_string(),
        model: form.model.to_string(),
        language: form.language.to_string(),
        timeout_s: form.timeout_s,
        custom_prompt: form.custom_prompt.to_string(),
        context_segments: form.context_segments,
        context_chars: form.context_chars,
    }
}

fn install_settings<C: ManagerController>(
    wiring: &Wiring<C>,
    window: &shinki_emu_manager_ui_slint::ManagerWindow,
) {
    let settings = window.global::<Settings>();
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
    let w = wiring.clone();
    settings.on_save_translation_provider(move |id, name, preset, form, secret| {
        w.run(|c| {
            c.save_translation_provider(
                id.as_str(),
                name.as_str(),
                preset.as_str(),
                &translation_form(&form),
                secret.as_str(),
            )
        })
    });
    let w = wiring.clone();
    settings.on_test_translation(move |id, form, secret| {
        w.run(|c| {
            c.test_translation_connection(id.as_str(), &translation_form(&form), secret.as_str())
        })
    });
    let w = wiring.clone();
    settings.on_activate_translation_provider(move |id| {
        w.run(|c| c.activate_translation_provider(id.as_str()))
    });
    let w = wiring.clone();
    settings.on_duplicate_translation_provider(move |id| {
        w.run(|c| c.duplicate_translation_provider(id.as_str()))
    });
    let w = wiring.clone();
    settings.on_delete_translation_provider(move |id| {
        w.run(|c| c.delete_translation_provider(id.as_str()))
    });
    let w = wiring.clone();
    settings
        .on_set_translation_enabled(move |enabled| w.run(|c| c.set_translation_enabled(enabled)));
    let w = wiring.clone();
    settings.on_set_sensitive_covers(move |enabled| w.run(|c| c.set_sensitive_covers(enabled)));
    let w = wiring.clone();
    settings.on_set_metadata_provider(move |provider| {
        w.run(|c| c.set_metadata_provider(provider.as_str()))
    });
    let w = wiring.clone();
    settings.on_save_bangumi_token(move |token| w.run(|c| c.save_bangumi_token(token.as_str())));
    let w = wiring.clone();
    settings.on_clear_bangumi_token(move || w.run(|c| c.clear_bangumi_token()));
    let w = wiring.clone();
    settings
        .on_set_gamepad_enabled(move |enabled| w.run_mapping(|c| c.set_gamepad_enabled(enabled)));
    let w = wiring.clone();
    settings.on_set_deadzone(move |deadzone| {
        w.run_mapping(|c| c.set_gamepad_deadzone(deadzone.as_str()))
    });
    let w = wiring.clone();
    settings.on_reset_bindings(move || w.run_mapping(|c| c.reset_gamepad_bindings()));
    let w = wiring.clone();
    settings.on_add_root(move || {
        let w = w.clone();
        platform::pick_library_folder(
            tr!("添加库目录"),
            Box::new(move |picked| w.run(|c| c.add_game_directory(&picked?))),
        );
    });
    let w = wiring.clone();
    settings.on_remove_root(move |path| w.run(|c| c.remove_library_root(path.as_str())));
    let w = wiring.clone();
    settings.on_restore_game(move |game_id| w.run(|c| c.restore_game(game_id.as_str())));
    let w = wiring.clone();
    settings.on_delete_excluded_game(move |game_id| {
        w.run(|c| c.delete_excluded_game(game_id.as_str()));
    });
}

fn install_cores<C: ManagerController>(
    wiring: &Wiring<C>,
    window: &shinki_emu_manager_ui_slint::ManagerWindow,
    restart: &std::rc::Rc<dyn Fn()>,
) {
    let cores = window.global::<Cores>();
    let w = wiring.clone();
    cores.on_install_local(move || {
        let w = w.clone();
        platform::pick_file(
            tr!("从本地安装核心"),
            &[platform::FileFilter {
                label: tr!("核心包"),
                extensions: &["zip"],
            }],
            Box::new(move |picked| w.run(|c| c.install_core(&picked?))),
        );
    });
    let w = wiring.clone();
    cores.on_install_online(move |id, origin| {
        w.run(|c| c.install_online_core(id.as_str(), origin.as_str()))
    });
    let w = wiring.clone();
    cores.on_add_source(move |url| w.run(|c| c.add_core_source(url.as_str())));
    let w = wiring.clone();
    cores
        .on_toggle_source(move |id, enabled| w.run(|c| c.toggle_core_source(id.as_str(), enabled)));
    let w = wiring.clone();
    cores.on_remove_source(move |id| w.run(|c| c.remove_core_source(id.as_str())));
    let w = wiring.clone();
    cores.on_refresh_sources(move || w.run(|c| c.refresh_core_sources()));
    let w = wiring.clone();
    cores.on_confirm_replacement(move || {
        let result = w.controller.borrow_mut().confirm_core_replacement();
        if result.is_err() {
            let model = w.controller.borrow_mut().model();
            if model.is_ok() {
                w.show(model);
            }
        }
        w.show(result);
    });
    let w = wiring.clone();
    cores.on_cancel_replacement(move || w.run(|c| c.cancel_core_replacement()));
    let w = wiring.clone();
    cores.on_update_all(move || w.run(|c| c.update_all_cores()));
    let w = wiring.clone();
    cores.on_retry_failed(move || w.run(|c| c.retry_failed_cores()));
    let w = wiring.clone();
    cores
        .on_cancel_download(move |plugin_id| w.run(|c| c.cancel_core_download(plugin_id.as_str())));
    let w = wiring.clone();
    cores.on_cancel_all(move || w.run(|c| c.cancel_core_batch()));
    let w = wiring.clone();
    cores.on_dismiss_batch(move || w.run(|c| c.dismiss_core_batch()));
    let w = wiring.clone();
    cores.on_uninstall(move |stem| w.run(|c| c.uninstall_core(stem.as_str())));
    let w = wiring.clone();
    cores.on_diagnose(move |plugin_id| w.run(|c| c.diagnose_core(plugin_id.as_str())));
    let restart_app = restart.clone();
    cores.on_restart(move || restart_app());
    let w = wiring.clone();
    cores.on_select_defaults(move |plugin_id| {
        w.run(|c| c.select_emulator_defaults(plugin_id.as_str()))
    });
    let default_plugin = |w: &Wiring<C>| {
        w.window
            .upgrade()
            .map(|window| window.global::<Cores>().get_default_plugin())
    };
    let w = wiring.clone();
    cores.on_default_field_changed(move |key, value| {
        if let Some(plugin) = default_plugin(&w) {
            w.run_field(FieldScope::EmulatorDefault, key.as_str(), |c| {
                c.set_emulator_default(plugin.as_str(), key.as_str(), value.as_str())
            });
        }
    });
    let w = wiring.clone();
    cores.on_reset_default_field(move |key| {
        if let Some(plugin) = default_plugin(&w) {
            w.run_field(FieldScope::EmulatorDefault, key.as_str(), |c| {
                c.reset_emulator_default(plugin.as_str(), key.as_str())
            });
        }
    });
    let w = wiring.clone();
    cores.on_pick_default_path(move |key| {
        if let Some(plugin) = default_plugin(&w) {
            library_callbacks::pick_config_path(&w, "", key.as_str(), Some(plugin));
        }
    });
    let w = wiring.clone();
    cores.on_set_default_render(move |mode, width, height| {
        let Some(plugin) = default_plugin(&w) else {
            return;
        };
        w.run_field(FieldScope::DefaultRender, "", |c| {
            let preference = library_callbacks::render_choice(mode.as_str(), width, height)?
                .unwrap_or(shinki_emu_manager_core::RenderPreference::Default);
            c.set_emulator_render_default(plugin.as_str(), preference)
        });
    });
}

fn install_onboarding<C: ManagerController>(
    wiring: &Wiring<C>,
    window: &shinki_emu_manager_ui_slint::ManagerWindow,
) {
    let onboarding = window.global::<Onboarding>();
    let w = wiring.clone();
    onboarding.on_add_root(move || {
        let w = w.clone();
        platform::pick_library_folder(
            tr!("添加库目录"),
            Box::new(move |picked| w.run(|c| c.add_game_directory(&picked?))),
        );
    });
    let w = wiring.clone();
    onboarding.on_remove_root(move |path| w.run(|c| c.remove_library_root(path.as_str())));
    let w = wiring.clone();
    onboarding.on_finish(move || {
        let result = w.controller.borrow_mut().finish_onboarding();
        let finished = result.is_ok();
        w.show(result);
        if finished && let Some(window) = w.window.upgrade() {
            window.global::<App>().set_page("library".into());
        }
    });
}
