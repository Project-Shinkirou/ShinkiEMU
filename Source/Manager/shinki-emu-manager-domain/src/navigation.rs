//! Shared application state for library navigation and filters.
#[derive(Clone)]
pub struct LibraryController {
    pub selected_case_id: Option<String>,
    pub search_query: String,
    pub library_sort: String,
    pub compatibility_filter: String,
    pub engine_filter: String,
    pub playability_filter: String,
    pub metadata_filter: String,
    pub play_status_filter: String,
}
impl Default for LibraryController {
    fn default() -> Self {
        Self {
            selected_case_id: None,
            search_query: String::new(),
            library_sort: "title".into(),
            compatibility_filter: "all".into(),
            engine_filter: String::new(),
            playability_filter: "all".into(),
            metadata_filter: "all".into(),
            play_status_filter: "all".into(),
        }
    }
}
impl LibraryController {
    pub fn select(&mut self, id: &str) {
        self.selected_case_id = (!id.is_empty()).then(|| id.to_owned());
    }
    pub fn filters(&self) -> super::Filters<'_> {
        super::Filters {
            engine: &self.engine_filter,
            compatibility: &self.compatibility_filter,
            playability: &self.playability_filter,
            metadata: &self.metadata_filter,
            play_status: &self.play_status_filter,
        }
    }
    pub fn search(&mut self, query: &str) -> Result<(), String> {
        if query.chars().count() > 256 {
            return Err("SHINKI_EMU_SEARCH_QUERY_BOUNDS".into());
        }
        self.search_query = query.into();
        Ok(())
    }
    pub fn set_library_sort(&mut self, mode: &str) -> Result<(), String> {
        if !matches!(mode, "title" | "recent" | "play_time") {
            return Err("SHINKI_EMU_LIBRARY_SORT_INVALID".into());
        }
        self.library_sort = mode.into();
        Ok(())
    }
    pub fn set_compatibility_filter(&mut self, filter: &str) -> Result<(), String> {
        if !matches!(
            filter,
            "all" | "unknown" | "perfect" | "completable" | "flawed" | "boot_only" | "unplayable"
        ) {
            return Err("SHINKI_EMU_COMPATIBILITY_FILTER_INVALID".into());
        }
        self.compatibility_filter = filter.into();
        Ok(())
    }
    pub fn set_engine_filter(&mut self, filter: &str) -> Result<(), String> {
        if !filter.is_empty()
            && filter != "unrecognized"
            && shinki_emu_probe::engine_families::label(filter).is_none()
        {
            return Err("SHINKI_EMU_ENGINE_FILTER_INVALID".into());
        }
        self.engine_filter = filter.into();
        Ok(())
    }
    pub fn set_playability_filter(&mut self, filter: &str) -> Result<(), String> {
        if !matches!(filter, "all" | "ready" | "missing_core" | "unrecognized") {
            return Err("SHINKI_EMU_PLAYABILITY_FILTER_INVALID".into());
        }
        self.playability_filter = filter.into();
        Ok(())
    }
    pub fn set_metadata_filter(&mut self, filter: &str) -> Result<(), String> {
        if !matches!(filter, "all" | "linked" | "unlinked") {
            return Err("SHINKI_EMU_METADATA_FILTER_INVALID".into());
        }
        self.metadata_filter = filter.into();
        Ok(())
    }
    pub fn set_play_status_filter(&mut self, filter: &str) -> Result<(), String> {
        if !matches!(filter, "all" | "played" | "unplayed") {
            return Err("SHINKI_EMU_PLAY_STATUS_FILTER_INVALID".into());
        }
        self.play_status_filter = filter.into();
        Ok(())
    }
    pub fn reset_library_filters(&mut self) -> Result<(), String> {
        self.search_query.clear();
        self.compatibility_filter = "all".into();
        self.engine_filter.clear();
        self.playability_filter = "all".into();
        self.metadata_filter = "all".into();
        self.play_status_filter = "all".into();
        Ok(())
    }
}

impl LibraryController {
    pub fn view(&self) -> shinki_emu_manager_ui_slint::LibraryViewModel {
        shinki_emu_manager_ui_slint::LibraryViewModel {
            query: self.search_query.clone(),
            sort: self.library_sort.clone(),
            compat_filter: self.compatibility_filter.clone(),
            engine_filter: self.engine_filter.clone(),
            playability_filter: self.playability_filter.clone(),
            metadata_filter: self.metadata_filter.clone(),
            play_status_filter: self.play_status_filter.clone(),
            active_filter_count: self.filters().count(),

            selected_id: self.selected_case_id.clone().unwrap_or_default(),
            ..Default::default()
        }
    }
}

impl LibraryController {
    pub fn cards(&self,mut rows:Vec<super::LibraryRow>)->Vec<shinki_emu_manager_ui_slint::GameCardViewModel>{
        super::sort_library(&mut rows,&self.library_sort);
        rows.into_iter().map(|row|row.0).collect()
    }
}
