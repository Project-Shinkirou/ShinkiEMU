mod adapter;
mod config_model;
mod covers;
pub mod fonts;
pub mod i18n;
mod list_model;
mod notices;

slint::include_modules!();

/// Global caption defaults shared by desktop and browser settings.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CaptionPreferences {
    pub mode: i32,
    pub size: i32,
    pub font: String,
    pub weight: i32,
    pub italic: bool,
    pub tint: i32,
    pub opacity: i32,
}

impl CaptionPreferences {
    pub fn read(app: &App<'_>) -> Self {
        Self {
            mode: app.get_caption_mode(),
            size: app.get_caption_size(),
            font: app.get_caption_font().into(),
            weight: app.get_caption_weight(),
            italic: app.get_caption_italic(),
            tint: app.get_caption_tint(),
            opacity: app.get_caption_opacity(),
        }
    }

    pub fn apply(self, app: &App<'_>) {
        app.set_caption_mode(self.mode.clamp(0, 3));
        app.set_caption_size(self.size.clamp(12, 50));
        app.set_caption_font(match self.font.as_str() {
            "Noto Sans SC" | "Noto Sans JP" | "SimSun" | "KaiTi" => self.font.into(),
            _ => Default::default(),
        });
        app.set_caption_weight(match self.weight {
            400 | 600 | 700 => self.weight,
            _ => 600,
        });
        app.set_caption_italic(self.italic);
        app.set_caption_tint(self.tint.clamp(0, 2));
        app.set_caption_opacity(self.opacity.clamp(0, 100));
    }
}


pub use adapter::SlintManagerAdapter;
pub use notices::{ErrorText, describe_error, report_error};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ManagerViewModel {
    pub app: AppViewModel,
    pub network: NetworkViewModel,
    pub library: LibraryViewModel,
    pub selection: SelectionViewModel,
    pub game_settings: GameSettingsViewModel,
    pub patch: PatchViewModel,
    pub cores: CoresViewModel,
    pub notices: NoticesViewModel,
    pub settings: SettingsViewModel,
    pub self_update: SelfUpdateViewModel,
    pub filters: FiltersViewModel,
    pub session: SessionViewModel,
    pub onboarding: OnboardingViewModel,
    pub store: StoreViewModel,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct AppViewModel {
    pub version: String,
    pub build: String,
    pub appearance: AppearanceViewModel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppearanceViewModel {
    pub theme_mode: String,
    pub density: String,
    pub cover_size: String,
    pub view_mode: String,
    pub reduce_motion: bool,
    pub cover_badges: bool,
    pub language: String,
}

impl Default for AppearanceViewModel {
    fn default() -> Self {
        Self {
            theme_mode: "system".into(),
            density: "comfortable".into(),
            cover_size: "medium".into(),
            view_mode: "grid".into(),
            reduce_motion: false,
            cover_badges: true,
            language: "system".into(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChoiceViewModel {
    pub id: String,
    pub label: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NetworkViewModel {
    pub syncing: bool,
    pub sync_status: String,
    pub source: String,
}

/// Manager self-update check. ShinkiEMU only detects and announces releases;
/// it never downloads or installs them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SelfUpdateViewModel {
    pub current_version: String,
    pub include_prerelease: bool,
    /// `"idle"`, `"checking"`, `"up-to-date"`, `"available"` or `"failed"`.
    pub status: String,
    /// Localized reason shown under 检查失败 while `status` is `"failed"`.
    pub failure_reason: String,
    pub latest_version: String,
    /// Plain-text release notes excerpt.
    pub notes_summary: String,
    /// Release page for this platform, opened by [`SelfUpdateAction::OpenDownload`].
    pub download_url: String,
    /// Locale-neutral time of the last finished check; empty if never.
    pub last_checked: String,
    pub ignored_version: String,
    /// The non-blocking new-version banner is shown.
    pub banner_visible: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelfUpdateAction {
    CheckNow,
    SetIncludePrerelease(bool),
    OpenDownload,
    /// Never announce `latest_version` again.
    IgnoreVersion,
    /// Hide the banner for this session only.
    DismissUntilLater,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LibraryViewModel {
    pub games: Vec<GameCardViewModel>,
    pub total_count: i32,
    pub query: String,
    pub sort: String,
    pub compat_filter: String,
    pub engine_filter: String,
    pub playability_filter: String,
    pub metadata_filter: String,
    pub play_status_filter: String,
    pub active_filter_count: i32,
    pub engine_choices: Vec<ChoiceViewModel>,
    pub prepare_state: String,
    pub prepare_label: String,
    pub prepare_detail: String,
    pub last_scan: String,
    /// `None` means indeterminate progress.
    pub prepare_progress: Option<f32>,
    pub can_cancel_prepare: bool,
    pub can_refresh: bool,
    pub selected_id: String,
}

impl Default for LibraryViewModel {
    fn default() -> Self {
        Self {
            games: Vec::new(),
            total_count: 0,
            query: String::new(),
            sort: "title".into(),
            compat_filter: "all".into(),
            engine_filter: String::new(),
            playability_filter: "all".into(),
            metadata_filter: "all".into(),
            play_status_filter: "all".into(),
            active_filter_count: 0,
            engine_choices: Vec::new(),
            prepare_state: "idle".into(),
            prepare_label: String::new(),
            prepare_detail: String::new(),
            last_scan: String::new(),
            prepare_progress: None,
            can_cancel_prepare: false,
            can_refresh: false,
            selected_id: String::new(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GameCardViewModel {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    /// Tells installed copies of one VNDB work apart: the pinned release
    /// title, else the install directory name. Empty for a work installed once.
    pub version: String,
    pub cover_uri: String,
    /// No installed core matches the game's recognized engines.
    pub missing_core: bool,
    pub ready: bool,
    pub problem: String,
    /// Set only when `problem` is the Android provider-only cause: `"unmappable"` when
    /// the provider never maps to a path (all-files access cannot help), else `"provider"`.
    pub provider_access: String,
    pub play_time: String,
    pub last_played: String,
    pub compat: String,
}

/// A VNDB release, selected by its stable release id rather than its title.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReleaseViewModel {
    pub release_id: String,
    pub title: String,
    pub platforms: Vec<String>,
    pub released: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SelectionViewModel {
    pub game: SelectedGameViewModel,
    pub vndb_id: String,
    pub has_work_link: bool,
    pub emulator_choices: Vec<ChoiceViewModel>,
    pub compat: CompatViewModel,
    pub releases: Vec<ReleaseViewModel>,
    pub pinned_release: String,
    pub releases_busy: bool,
    pub release_error: String,
    /// Other installed copies linked to the same VNDB work: `(game id, version label)`.
    pub other_versions: Vec<ChoiceViewModel>,
    pub history: Vec<PlaySessionViewModel>,
    pub bangumi: BangumiViewModel,
    pub bangumi_summary: String,
    pub metadata_busy: bool,
    pub metadata_status: String,
    /// Request state, independent of the localized status message.
    pub metadata_error: bool,
    pub matches: Vec<MatchViewModel>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SelectedGameViewModel {
    pub id: String,
    pub title: String,
    pub folder_name: String,
    pub release_title: String,
    pub engine: String,
    pub engine_id: String,
    pub emulator: String,
    pub emulator_id: String,
    pub launchable: bool,
    pub missing_core: bool,
    pub problem: String,
    pub provider_access: String,
    pub play_time: String,
    pub last_played: String,
    pub developer: String,
    pub release_date: String,
    pub platforms: String,
    pub description: String,
    pub tags: String,
    pub aliases: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CompatViewModel {
    pub status: String,
    pub notes: String,
    pub updated: String,
    pub release_id: String,
    pub emulator_label: String,
    pub report_url: String,
    pub hint: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlaySessionViewModel {
    pub started: String,
    pub duration: String,
    pub ended_by: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MatchViewModel {
    pub id: String,
    pub provider: String,
    pub title: String,
    pub aliases: String,
    pub release_date: String,
    pub developer: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BangumiViewModel {
    pub status: String,
    pub rating: i32,
    pub note: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ConfigFieldViewModel {
    pub key: String,
    pub label: String,
    pub description: String,
    pub group: String,
    /// `bool | integer | float | string | enum | file | directory`
    pub kind: String,
    pub value: String,
    pub display_value: String,
    pub options: Vec<String>,
    pub option_values: Vec<String>,
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub unit: String,
    pub advanced: bool,
    pub overridden: bool,
    pub error: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GamepadBindingViewModel {
    pub id: String,
    pub label: String,
    pub key: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderViewModel {
    pub supported: bool,
    pub options: Vec<ChoiceViewModel>,
    pub mode: String,
    pub custom_width: i32,
    pub custom_height: i32,
    pub min: String,
    pub max: String,
    pub note: String,
    pub error: String,
}

impl Default for RenderViewModel {
    fn default() -> Self {
        Self {
            supported: false,
            options: Vec::new(),
            mode: "default".into(),
            custom_width: 0,
            custom_height: 0,
            min: String::new(),
            max: String::new(),
            note: String::new(),
            error: String::new(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RecipeViewModel {
    pub id: String,
    pub title: String,
    pub recommended: bool,
}

/// SHA256 check of one file a patch script downloaded.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PatchVerify {
    /// Still downloading, or the script gave no expected digest yet.
    #[default]
    Pending,
    Ok,
    /// SHA256 differed or the file could not be checked; the reason is in `PatchStateViewModel::error`.
    Failed,
}

/// One file a patch script downloads during a run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PatchDownloadViewModel {
    pub name: String,
    pub completed: u64,
    pub total: Option<u64>,
    /// Expected SHA256 declared by the script; empty when it declared none.
    pub sha256: String,
    pub verify: PatchVerify,
}

/// One verification step a patch script reported, in order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PatchCheckViewModel {
    pub label: String,
    /// `None` while the check is running.
    pub passed: Option<bool>,
    pub detail: String,
}

/// Conversion job state; `step` is 0 before a run, 4 while running or failed, 5 once imported.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PatchStateViewModel {
    pub step: i32,
    pub running: bool,
    pub phase: String,
    pub completed: u64,
    pub total: Option<u64>,
    pub output: String,
    /// Failure text; script errors are carried verbatim.
    pub error: String,
    pub can_start: bool,
    pub script: String,
    pub patch_directory: String,
    pub output_directory: String,
    pub in_place: bool,
    pub has_backup: bool,
    pub downloads: Vec<PatchDownloadViewModel>,
    pub checks: Vec<PatchCheckViewModel>,
    /// The failed run's transaction was rolled back; no game or output files were kept.
    pub rolled_back: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PatchGameViewModel {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub cover_uri: String,
    pub linked: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatchViewModel {
    pub games: Vec<PatchGameViewModel>,
    pub total_games: i32,
    pub query: String,
    pub link_filter: String,
    /// Empty `id` when no game is selected.
    pub game: PatchGameViewModel,
    pub recipes: Vec<RecipeViewModel>,
    pub hint: String,
    pub state: PatchStateViewModel,
}

impl Default for PatchViewModel {
    fn default() -> Self {
        Self {
            games: Vec::new(),
            total_games: 0,
            query: String::new(),
            link_filter: "all".into(),
            game: PatchGameViewModel::default(),
            recipes: Vec::new(),
            hint: String::new(),
            state: PatchStateViewModel::default(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct GameSettingsViewModel {
    pub game_id: String,
    pub title: String,
    pub emulator_choices: Vec<ChoiceViewModel>,
    pub emulator_id: String,
    pub render: RenderViewModel,
    pub fields: Vec<ConfigFieldViewModel>,
    pub recommended_available: bool,
    pub recommended_summary: String,
    pub input_override: bool,
    pub bindings: Vec<GamepadBindingViewModel>,
    /// Empty fields with `ready` means the emulator really has no parameters.
    pub configuration_state: String,
    /// Error for this game's selected configuration. Independent of global notices.
    pub configuration_error: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct CoresViewModel {
    pub items: Vec<CoreViewModel>,
    /// Engine families supported by the current platform, keyed by family ID.
    pub engines: Vec<ChoiceViewModel>,
    pub restart_required: bool,
    /// Installed cores with a newer release, for the navigation badge.
    pub updates_available: i32,
    /// Of those, the ones 全部更新 would start now.
    pub update_all_count: i32,
    /// Online core install, update and Sources management exist in this build.
    /// When false (`no-core-download`, iOS, OHOS) no network catalogs or downloads appear.
    pub online_downloads: bool,
    /// Local `.zip` core package import exists in this build (Desktop and Android).
    /// When false alongside `online_downloads == false`, only bundled cores are shown.
    pub local_install: bool,
    /// Subscribed core catalog sources shown in 核心 → 软件源.
    pub sources: Vec<CoreSourceViewModel>,
    pub sources_syncing: bool,
    /// Inline validation/add error for the add-source URL field.
    pub source_error: String,
    /// Incremented after each successful source addition so the input field clears.
    pub source_added: u32,
    /// Non-empty `package_id` displays the single explicit replacement consent dialog.
    pub pending_replacement: CoreReplacementViewModel,
    pub batch: CoreBatchViewModel,
    pub default_fields: Vec<ConfigFieldViewModel>,
    pub default_plugin: String,
    /// Empty until the user opens one core's defaults.
    pub default_configuration_state: String,
    /// Error for `default_plugin`. Independent of global notices.
    pub default_configuration_error: String,
    pub default_render: RenderViewModel,
}

/// One subscribed core catalog source shown in 核心 → 软件源.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CoreSourceViewModel {
    /// Canonical source key: `"official"` or normalized HTTPS catalog root URL.
    pub id: String,
    pub name: String,
    pub url: String,
    pub official: bool,
    pub enabled: bool,
    /// `"" | idle | syncing | ready | error`
    pub status: String,
    pub last_synced: String,
    pub core_count: i32,
    pub error: String,
}

/// Pending single explicit replacement consent; empty `package_id` means closed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CoreReplacementViewModel {
    pub package_id: String,
    pub display_name: String,
    pub current_origin: String,
    pub current_origin_url: String,
    pub current_version: String,
    pub incoming_origin: String,
    pub incoming_origin_url: String,
    pub incoming_version: String,
    pub note: String,
}

/// One 全部更新 run; `state` is empty when none was started this session.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CoreBatchViewModel {
    /// `"" | running | finished`
    pub state: String,
    pub total: i32,
    pub succeeded: i32,
    pub failed: i32,
    pub cancelled: i32,
    /// Share of the batch done, 0..=1; a running item counts by its bytes.
    pub progress: f32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CoreEngineViewModel {
    pub family_id: String,
    pub name: String,
    pub implementations: Vec<CoreImplementationViewModel>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CoreImplementationViewModel {
    pub id: String,
    pub confirmed: bool,
    pub capabilities: Vec<String>,
    pub extensions: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CoreViewModel {
    pub id: String,
    /// Directory stem for disk actions and package logs; empty if there is no directory.
    pub stem: String,
    pub name: String,
    /// Primary stable family ID, empty when the package's engine is unknown.
    pub engine_id: String,
    /// All known engine family IDs supported by this specific card (per-card, source-aware).
    pub engine_ids: Vec<String>,
    pub engine: String,
    pub version: String,
    /// `loaded | installed | loading | failed | unavailable | pending-install | pending-update | pending-removal | available`
    pub state: String,
    /// `bundled | user | local | official | third-party | online`
    pub source: String,
    /// Canonical origin kind: `bundled | local | official | third-party` (empty falls back to `source`).
    pub origin_kind: String,
    /// Canonical source key: `""`, `"official"`, or normalized HTTPS catalog root URL.
    pub origin_id: String,
    /// Display label for the origin; empty falls back to localized `origin_kind`/`source`.
    pub origin_label: String,
    pub message: String,
    pub engines: Vec<CoreEngineViewModel>,
    pub upstream_repo: String,
    pub upstream_revision: String,
    pub upstream_commit_url: String,
    /// Known logical implementations in this package (`id` = plugin_id, `label` = canonical family + ID).
    pub implementations: Vec<ChoiceViewModel>,
    /// Unrecognized engine families ignored in a mixed package.
    pub ignored_families: Vec<String>,
    pub removable: bool,
    /// True when an `available` online core shares a package ID with an installed core from another origin.
    pub replace_action: bool,
    pub update_version: String,
    pub download: CoreDownloadViewModel,
}

/// Online install or update of one core.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CoreDownloadViewModel {
    /// `"" | queued | downloading | verifying | installing | failed`
    pub phase: String,
    pub received: u64,
    /// Zero while the size is unknown.
    pub total: u64,
    pub bytes_per_second: u64,
    /// Localized reason while `phase` is `failed`.
    pub error: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct NoticesViewModel {
    /// An active problem that must remain visible alongside transient host notices.
    pub priority: Option<NoticeViewModel>,
    pub items: Vec<NoticeViewModel>,
    pub snackbar: SnackbarViewModel,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NoticeViewModel {
    pub id: String,
    pub severity: String,
    pub title: String,
    pub detail: String,
    pub code: String,
    pub core: String,
}

/// A new `serial` shows `text` again even when it repeats.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SnackbarViewModel {
    pub serial: u32,
    pub text: String,
    pub action: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TranslationFormViewModel {
    pub provider: String,
    pub base_url: String,
    pub openai_api: String,
    pub model: String,
    pub language: String,
    pub timeout_s: i32,
    pub custom_prompt: String,
    pub context_segments: i32,
    pub context_chars: i32,
}

/// One saved translation service provider card.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TranslationProviderViewModel {
    pub id: String,
    pub name: String,
    /// Preset id the card was created from, `custom` otherwise.
    pub preset: String,
    /// Game sessions translate through this card.
    pub active: bool,
    pub form: TranslationFormViewModel,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExcludedViewModel {
    pub id: String,
    pub title: String,
    pub location: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsViewModel {
    pub translation_providers: Vec<TranslationProviderViewModel>,
    pub translation_enabled: bool,
    pub models: Vec<String>,
    pub translation_status: String,
    /// Card id `models` and `translation_status` belong to; empty for an unsaved card.
    pub translation_test_for: String,
    /// Changes after every successful card save.
    pub translation_saved: u32,
    pub sensitive_covers: bool,
    pub metadata_provider: String,
    pub effective_metadata_provider: String,
    pub bangumi_token_saved: bool,
    pub compat_summary: String,
    pub gamepad_enabled: bool,
    pub deadzone: String,
    pub bindings: Vec<GamepadBindingViewModel>,
    pub roots: Vec<String>,
    pub excluded: Vec<ExcludedViewModel>,
}

impl Default for SettingsViewModel {
    fn default() -> Self {
        Self {
            translation_providers: Vec::new(),
            translation_enabled: false,
            models: Vec::new(),
            translation_status: String::new(),
            translation_test_for: String::new(),
            translation_saved: 0,
            sensitive_covers: false,
            metadata_provider: "auto".into(),
            effective_metadata_provider: "nextmoe".into(),
            bangumi_token_saved: false,
            compat_summary: String::new(),
            gamepad_enabled: true,
            deadzone: "medium".into(),
            bindings: Vec::new(),
            roots: Vec::new(),
            excluded: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilterStageViewModel {
    pub id: String,
    pub label: String,
    pub available: bool,
    pub unavailable_reason: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FiltersViewModel {
    pub can_restore: bool,
    pub preset: String,
    pub fields: Vec<ConfigFieldViewModel>,
    pub stages: Vec<FilterStageViewModel>,
    /// Zero-based index in `stages`, or -1 for an empty chain.
    pub selected_stage: i32,
    pub choices: Vec<FilterStageViewModel>,
    pub source_unavailable_reason: String,
}

impl Default for FiltersViewModel {
    fn default() -> Self {
        Self {
            can_restore: false,
            preset: "none".into(),
            fields: Vec::new(),
            stages: Vec::new(),
            selected_stage: -1,
            choices: Vec::new(),
            source_unavailable_reason: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionViewModel {
    /// `opening | running`
    pub phase: String,
    pub launch_title: String,
    /// Library card whose cached cover becomes `Session.launch-cover`.
    pub launch_game_id: String,
    pub actions: Vec<EngineActionViewModel>,
    pub action_message: String,
    pub action_serial: u32,
}

impl Default for SessionViewModel {
    fn default() -> Self {
        Self {
            phase: "opening".into(),
            launch_title: String::new(),
            launch_game_id: String::new(),
            actions: Vec::new(),
            action_message: String::new(),
            action_serial: 0,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EngineActionViewModel {
    pub control: i32,
    pub label: String,
    pub icon: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OnboardingViewModel {
    pub roots: Vec<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum StoreLoginState {
    #[default]
    SignedOut,
    Connecting,
    EmailCode,
    MobileCode,
    MobileConfirmation,
    QrCode,
    SignedIn,
    Error,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum StoreLoadState {
    #[default]
    Idle,
    Loading,
    Ready,
    Error,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum StoreTransferState {
    #[default]
    Idle,
    Preparing,
    Downloading,
    Verifying,
    Cancelling,
    Cancelled,
    Complete,
    Error,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct StoreViewModel {
    pub providers: Vec<ChoiceViewModel>,
    pub provider_id: String,
    pub provider_name: String,
    pub can_qr: bool,
    pub can_credentials: bool,
    /// The provider signs in on its own pages in the embedded webview.
    pub can_web: bool,
    pub has_branches: bool,
    pub has_depots: bool,
    pub can_verify: bool,
    pub login_state: StoreLoginState,
    pub account_name: String,
    pub can_import_local: bool,
    pub qr_url: String,
    pub guard_hint: String,
    pub status: String,
    pub error: String,
    pub library_state: StoreLoadState,
    pub games: Vec<StoreGameViewModel>,
    pub query: String,
    pub selected_title_id: String,
    pub depots: Vec<StoreDepotViewModel>,
    pub branches: Vec<ChoiceViewModel>,
    pub selected_branch: String,
    pub branch_password: String,
    pub library_root: String,
    pub transfer: StoreTransferViewModel,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StoreGameViewModel {
    pub title_id: String,
    pub name: String,
    pub size_bytes: u64,
    pub platforms: Vec<String>,
    pub languages: Vec<String>,
    pub installed: bool,
    pub update_available: bool,
    pub update_unknown: bool,
    pub unavailable_reason: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StoreDepotViewModel {
    pub depot_id: String,
    pub name: String,
    pub platform: String,
    pub language: String,
    pub size_bytes: u64,
    pub selected: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct StoreTransferViewModel {
    pub state: StoreTransferState,
    pub title_id: String,
    pub bytes_done: u64,
    pub bytes_total: u64,
    pub files_done: u64,
    pub files_total: u64,
    pub speed_bytes_per_second: u64,
    pub eta_seconds: u64,
    pub progress: Option<f32>,
    pub status: String,
    pub error: String,
    pub notice: String,
    pub destination: String,
}

/// Secret-bearing actions deliberately do not implement Debug.
pub enum StoreAction {
    Open,
    SelectProvider {
        id: String,
    },
    /// Open the provider's sign-in page in the embedded webview. The host
    /// owns the webview, so it handles this and `CancelWebLogin` itself.
    WebLogin,
    CancelWebLogin,
    OpenDestination,
    Login {
        account: String,
        password: String,
    },
    QrLogin,
    ImportLocal,
    SubmitGuard {
        code: String,
    },
    Logout,
    RefreshLibrary,
    Search {
        query: String,
    },
    SelectGame {
        title_id: String,
    },
    SelectDepot {
        depot_id: String,
        selected: bool,
    },
    SelectBranch {
        branch: String,
        password: String,
    },
    ChooseLibraryRoot,
    SetLibraryRoot {
        path: String,
    },
    Download,
    Cancel,
    CheckUpdates,
    Verify,
}
