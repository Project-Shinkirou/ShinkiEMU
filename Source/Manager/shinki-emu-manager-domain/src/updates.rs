//! Manager release selection and presentation. Transport and installation belong to the host.
use shinki_emu_manager_ui_slint::{SelfUpdateViewModel, tr};
use shinki_emu_self_update::{self as updates, Release};
pub use shinki_emu_self_update::{
    CheckError, MAX_PAGES, MAX_RESPONSE_BYTES, PAGE_SIZE, RELEASES_API, Settings,
};

pub struct ReleaseState {
    pub settings: updates::Settings,
    pub current: semver::Version,
    pub latest: Option<Release>,
    pub status: &'static str,
    pub failure: String,
    pub last_checked: String,
    pub dismissed: bool,
    pub manual: bool,
    pub retry_at: Option<u64>,
}
impl ReleaseState {
    pub fn new(current: &str, settings: Settings) -> Result<Self, String> {
        Ok(Self {
            settings,
            current: semver::Version::parse(current).map_err(|e| e.to_string())?,
            latest: None,
            status: "idle",
            failure: String::new(),
            last_checked: String::new(),
            dismissed: false,
            manual: false,
            retry_at: None,
        })
    }
    pub fn set_prerelease(&mut self, enabled: bool) {
        self.settings.include_prerelease = Some(enabled);
        self.latest = None;
        self.status = "idle";
        self.dismissed = false;
        self.failure.clear();
    }
    pub fn ignore(&mut self) {
        if let Some(latest) = &self.latest {
            self.settings
                .ignored_versions
                .insert(latest.version.to_string());
        }
    }
    pub fn view(&self) -> SelfUpdateViewModel {
        let ignored = self
            .latest
            .as_ref()
            .is_some_and(|latest| self.settings.is_ignored(&latest.version));
        SelfUpdateViewModel {
            current_version: self.current.to_string(),
            include_prerelease: self.settings.include_prerelease(&self.current),
            status: self.status.into(),
            failure_reason: self.failure.clone(),
            latest_version: self
                .latest
                .as_ref()
                .map(|r| r.version.to_string())
                .unwrap_or_default(),
            notes_summary: self
                .latest
                .as_ref()
                .map(|r| r.notes.clone())
                .unwrap_or_default(),
            download_url: self
                .latest
                .as_ref()
                .map(|r| r.download_url.clone())
                .unwrap_or_default(),
            last_checked: self.last_checked.clone(),
            ignored_version: if ignored {
                self.latest
                    .as_ref()
                    .map(|r| r.version.to_string())
                    .unwrap_or_default()
            } else {
                String::new()
            },
            banner_visible: self.status == "available" && !ignored && !self.dismissed,
        }
    }

    pub fn accept(&mut self, result: Result<Option<Release>, CheckError>, now: String) {
        self.last_checked = now;
        match result {
            Ok(latest) => {
                let latest =
                    latest.filter(|release| updates::is_update(&self.current, &release.version));
                if self.latest.as_ref().map(|release| &release.version)
                    != latest.as_ref().map(|release| &release.version)
                {
                    self.dismissed = false;
                }
                self.latest = latest;
                self.status = if self.latest.is_some() {
                    "available"
                } else {
                    "up-to-date"
                };
                self.failure.clear();
                self.retry_at = None;
                tracing::info!(event = "shinki.emu.manager.self_update_checked", current = %self.current,
                    latest = ?self.latest.as_ref().map(|r| r.version.to_string()), status = self.status);
            }
            Err(error) => {
                self.retry_at = error.retry_at;
                self.status = if self.manual { "failed" } else { "idle" };
                self.failure = if self.manual && error.retry_at.is_some() {
                    tr!("GitHub 请求已达速率限制，请稍后再试").into()
                } else if self.manual {
                    error.reason
                } else {
                    String::new()
                };
            }
        }
    }
    pub fn page(&self, entries: Vec<serde_json::Value>, latest: &mut Option<Release>) {
        updates::select_release(
            entries,
            self.settings.include_prerelease(&self.current),
            &self.current,
            "web",
            "wasm32",
            latest,
        );
    }
}
