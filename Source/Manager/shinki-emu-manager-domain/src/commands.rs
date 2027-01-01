//! Single Slint signal contract. Each host translates the same typed actions
//! into its service calls. Adding an action requires both dispatchers to handle it.
use shinki_emu_manager_ui_slint::{
    Cores, Filters, GameSettings, Library, ManagerWindow, Network, Onboarding, Selection, Settings,
};
use slint::{ComponentHandle, SharedString as Text};
use std::rc::Rc;

macro_rules! signals {
    ($bind:ident,$group:ident,$action:ident, {$($callback:ident => $variant:ident $(($($arg:ident:$ty:ty),+))?),+ $(,)?}) => {
        pub enum $action { $($variant $(($($ty),+))?),+ }
        pub fn $bind(window:&ManagerWindow,handle:impl Fn($action)+'static){
            let receiver=window.global::<$group>();
            let handle=Rc::new(handle);
            $({
                let handle=handle.clone();
                receiver.$callback(move |$($($arg),+)?|handle($action::$variant $(($($arg),+))?));
            })+
        }
    }
}

signals!(bind_library, Library, LibraryAction, {
    on_prepare => Prepare,
    on_cancel_prepare => CancelPrepare,
    on_add_directory => AddDirectory,
    on_search => Search(query:Text),
    on_set_sort => SetSort(mode:Text),
    on_set_compat_filter => SetCompatFilter(filter:Text),
    on_set_engine_filter => SetEngineFilter(filter:Text),
    on_set_playability_filter => SetPlayabilityFilter(filter:Text),
    on_set_metadata_filter => SetMetadataFilter(filter:Text),
    on_set_play_status_filter => SetPlayStatusFilter(filter:Text),
    on_reset_filters => ResetFilters,
    on_select => Select(game_id:Text),
    on_open_game_settings => OpenGameSettings(game_id:Text),
    on_remove => Remove(game_id:Text),
});

signals!(bind_selection, Selection, SelectionAction, {
    on_choose_emulator => ChooseEmulator(plugin_id:Text),
    on_pin_release => PinRelease(release_id:Text),
    on_fetch_releases => FetchReleases,
    on_search_metadata => SearchMetadata(query:Text),
    on_accept_match => AcceptMatch(candidate:Text),
    on_refresh_metadata => RefreshMetadata,
    on_unlink_metadata => UnlinkMetadata,
});

signals!(bind_game_settings, GameSettings, GameSettingsAction, {
    on_set_emulator => SetEmulator(plugin_id:Text),
    on_set_render => SetRender(mode:Text,width:i32,height:i32),
    on_field_changed => FieldChanged(key:Text,value:Text),
    on_reset_field => ResetField(key:Text),
    on_pick_path => PickPath(key:Text),
    on_apply_recommended => ApplyRecommended,
    on_set_input_override => SetInputOverride(enabled:bool),
});

signals!(bind_settings, Settings, SettingsAction, {
    on_set_sensitive_covers => SetSensitiveCovers(enabled:bool),
    on_set_metadata_provider => SetMetadataProvider(provider:Text),
    on_set_gamepad_enabled => SetGamepadEnabled(enabled:bool),
    on_set_deadzone => SetDeadzone(deadzone:Text),
    on_reset_bindings => ResetBindings,
    on_add_root => AddRoot,
    on_remove_root => RemoveRoot(path:Text),
    on_restore_game => RestoreGame(game_id:Text),
    on_delete_excluded_game => DeleteExcludedGame(game_id:Text),
});

signals!(bind_cores, Cores, CoresAction, {
    on_install_local => InstallLocal,
    on_install_online => InstallOnline(id:Text,origin:Text),
    on_add_source => AddSource(url:Text),
    on_toggle_source => ToggleSource(id:Text,enabled:bool),
    on_remove_source => RemoveSource(id:Text),
    on_refresh_sources => RefreshSources,
    on_confirm_replacement => ConfirmReplacement,
    on_cancel_replacement => CancelReplacement,
    on_update_all => UpdateAll,
    on_retry_failed => RetryFailed,
    on_cancel_download => CancelDownload(plugin_id:Text),
    on_cancel_all => CancelAll,
    on_dismiss_batch => DismissBatch,
    on_uninstall => Uninstall(stem:Text),
    on_diagnose => Diagnose(plugin_id:Text),
    on_select_defaults => SelectDefaults(plugin_id:Text),
    on_default_field_changed => DefaultFieldChanged(key:Text,value:Text),
    on_reset_default_field => ResetDefaultField(key:Text),
    on_set_default_render => SetDefaultRender(mode:Text,width:i32,height:i32),
});

signals!(bind_onboarding, Onboarding, OnboardingAction, {
    on_add_root => AddRoot,
    on_remove_root => RemoveRoot(path:Text),
    on_finish => Finish,
});

signals!(bind_network, Network, NetworkAction, {
    on_sync_now => SyncNow,
});

signals!(bind_filters, Filters, FiltersAction, {
    on_set_preset => SetPreset(preset:Text),
    on_restore => Restore,
    on_select_stage => SelectStage(index:i32),
    on_add_stage => AddStage(id:Text),
    on_remove_stage => RemoveStage(index:i32),
    on_move_stage => MoveStage(from:i32,to:i32),
    on_field_changed => FieldChanged(key:Text,value:Text),
    on_reset_parameters => ResetParameters,
});

use super::{AppearanceSettings, MAX_CONFIGURED_SCAN_DEPTH, effects, lifecycle};
use shinki_emu_manager_ui_slint::{App, Appearance, Logs};

pub enum Preference {
    Depth(usize),
    Output(Text),
    Presentation(Text),
    Log(Text),
}
pub fn valid_level(level: &str) -> bool {
    matches!(level, "error" | "warn" | "info" | "debug" | "trace")
}
pub fn bind_preferences(window: &ManagerWindow, handle: impl Fn(Preference) + 'static) {
    let settings = window.global::<Settings>();
    let handler = Rc::new(handle);
    let emit = handler.clone();
    settings.on_scan_depth_changed(move |choice| {
        if let Ok(depth) = choice.parse::<usize>()
            && depth <= MAX_CONFIGURED_SCAN_DEPTH
        {
            emit(Preference::Depth(depth));
        }
    });
    let emit = handler.clone();
    settings.on_output_scaling_changed(move |choice| {
        if matches!(choice.as_str(), "bilinear" | "nearest" | "lanczos3") {
            emit(Preference::Output(choice));
        }
    });
    let emit = handler.clone();
    settings.on_log_level_changed(move |level| {
        if valid_level(&level) {
            emit(Preference::Log(level));
        }
    });
    settings.on_presentation_limit_changed(move |choice| {
        if effects::valid_presentation_limit(&choice) {
            handler(Preference::Presentation(choice));
        }
    });
}

pub fn bind_appearance(
    window: &ManagerWindow,
    handle: impl Fn(AppearanceSettings, Appearance) + 'static,
) {
    window
        .global::<App>()
        .on_appearance_changed(move |appearance| {
            handle(lifecycle::appearance_settings(&appearance), appearance)
        });
}
pub fn bind_launch(window: &ManagerWindow, launch: impl Fn(Text) + 'static) {
    window.global::<Library>().on_launch(launch);
}
pub fn bind_logs(window: &ManagerWindow, load: impl Fn(Text) + 'static) {
    window.global::<Logs>().on_load(load);
}
pub fn bind_restart(window: &ManagerWindow, restart: impl Fn() + 'static) {
    let app = Rc::new(restart);
    let core = app.clone();
    window.global::<App>().on_restart(move || app());
    window.global::<Cores>().on_restart(move || core());
}
pub fn bind_location(window: &ManagerWindow, open: impl Fn(Text) + 'static) {
    window.global::<App>().on_open_path(open);
}

use shinki_emu_manager_ui_slint::{Performance, Session};
/// Read the final menu state on the next event loop tick. Both renderers can
/// emit the signal while the previous model is still being applied.
pub fn bind_menu(window: &ManagerWindow, suspend: impl Fn(bool) + 'static) {
    let weak = window.as_weak();
    let suspend = Rc::new(suspend);
    window.global::<Session>().on_menu_changed(move || {
        let weak = weak.clone();
        let suspend = suspend.clone();
        slint::Timer::single_shot(std::time::Duration::ZERO, move || {
            if let Some(w) = weak.upgrade() {
                let s = w.global::<Session>();
                suspend(s.get_active() && s.get_menu_open());
            }
        });
    });
}
pub fn bind_leave(window: &ManagerWindow, leave: impl Fn() + 'static) {
    window.global::<Session>().on_leave(leave);
}
pub fn bind_fullscreen(window: &ManagerWindow, change: impl Fn(bool) + 'static) {
    window.global::<Session>().on_set_fullscreen(change);
}
pub fn bind_performance(window: &ManagerWindow, change: impl Fn(bool) + 'static) {
    window.global::<Performance>().on_set_visible(change);
}

use shinki_emu_manager_ui_slint::{BangumiProgress, Dialogs, Notices, Patch, TranslationForm};

signals!(bind_providers,Settings,ProviderAction,{
    on_save_translation_provider=>Save(id:Text,name:Text,preset:Text,form:TranslationForm,secret:Text),
    on_test_translation=>Test(id:Text,form:TranslationForm,secret:Text),
    on_test_translation_sample=>TestSample(id:Text,form:TranslationForm,secret:Text),
    on_activate_translation_provider=>Activate(id:Text),
    on_duplicate_translation_provider=>Duplicate(id:Text),
    on_delete_translation_provider=>Delete(id:Text),
    on_set_translation_enabled=>Enabled(value:bool),
    on_save_bangumi_token=>Token(value:Text),
    on_clear_bangumi_token=>ClearToken,
});
signals!(bind_collection,Selection,CollectionAction,{
    on_sync_bangumi=>Sync(progress:BangumiProgress),
});
signals!(bind_licenses,App,LicenseAction,{
    on_load_about_licenses=>List,
    on_read_about_license=>Read(index:i32),
});
signals!(bind_patch,Patch,PatchAction,{
    on_search=>Search(query:Text),
    on_set_link_filter=>Filter(filter:Text),
    on_select_game=>Game(id:Text),
    on_select_recipe=>Recipe(id:Text),
    on_pick_script=>Script,
    on_pick_directory=>Directory(kind:Text),
    on_set_mode=>InPlace(value:bool),
    on_restore=>Restore,
    on_start=>Start,
    on_cancel=>Cancel,
    on_open_output=>Open,
});
pub fn bind_log_export(w: &ManagerWindow, share: impl Fn() + 'static) {
    w.global::<App>().on_share_diagnostic_log(share);
}
pub fn bind_snackbar(w: &ManagerWindow, run: impl Fn() + 'static) {
    w.global::<Notices>().on_snackbar_action_clicked(run);
}
pub fn bind_folder(w: &ManagerWindow, open: impl Fn(Text) + 'static) {
    w.global::<Library>().on_open_folder(open);
}
pub fn bind_close_settings(w: &ManagerWindow, close: impl Fn() + 'static) {
    w.global::<GameSettings>().on_close(close);
}
pub fn bind_prepare_configuration(w: &ManagerWindow, prepare: impl Fn() + 'static) {
    w.global::<GameSettings>().on_prepare_configuration(prepare);
}
pub fn bind_default_path(w: &ManagerWindow, pick: impl Fn(Text) + 'static) {
    w.global::<Cores>().on_pick_default_path(pick);
}
pub fn bind_extension_setting(w: &ManagerWindow, change: impl Fn(Text, Text, bool) + 'static) {
    w.global::<Settings>().on_extension_setting(change);
}
pub fn bind_graphics(w: &ManagerWindow, change: impl Fn(Text) + 'static) {
    w.global::<Settings>().on_graphics_backend_changed(change);
}
pub fn bind_dialog_submit(w: &ManagerWindow, respond: impl Fn(i32, Text) + 'static) {
    w.global::<Dialogs>().on_modal_submit(respond);
}
pub fn bind_dialog_cancel(w: &ManagerWindow, cancel: impl Fn() + 'static) {
    w.global::<Dialogs>().on_modal_cancel(cancel);
}
pub fn bind_retry(w: &ManagerWindow, retry: impl Fn() + 'static) {
    w.global::<Dialogs>().on_retry(retry);
}
pub fn bind_input(w: &ManagerWindow, input: impl Fn(Text, bool, f32) + 'static) {
    w.global::<Session>().on_input(input);
}
pub fn bind_pointer(w: &ManagerWindow, changed: impl Fn() + 'static) {
    w.global::<Session>().on_pointer_state_changed(changed);
}
pub fn bind_engine_action(w: &ManagerWindow, send: impl Fn(i32) + 'static) {
    w.global::<Session>().on_engine_action(send);
}
