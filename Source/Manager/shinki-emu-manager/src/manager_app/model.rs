use super::*;
use shinki_emu_manager_domain::library::{self, GameView};
use shinki_emu_manager_domain::{GameSearchContext, matches_game_query, parse_search_terms};
use shinki_emu_manager_ui_slint::tr;
use shinki_emu_manager_ui_slint::{
    AppViewModel, BangumiViewModel, CoresViewModel, EngineActionViewModel, ExcludedViewModel,
    GameCardViewModel, GameSettingsViewModel, LibraryViewModel, NoticeViewModel, NoticesViewModel,
    OnboardingViewModel, PatchGameViewModel, PatchViewModel, SelectionViewModel, SessionViewModel,
    SettingsViewModel, describe_error,
};
use shinki_emu_probe::detection::EngineDetection;

impl ShinkiEmuManagerController {
    pub(super) fn model(&mut self) -> Result<ManagerViewModel, String> {
        let now_ms = unix_time_ms()?;
        let locale = shinki_emu_manager_ui_slint::i18n::current().id();
        let query_terms = parse_search_terms(self.navigation.search_query.trim());
        let patch_query_terms = parse_search_terms(self.patch_query.trim());
        let shinki_emu_manager_core::LibrarySnapshot {
            mut games,
            play_stats,
            identities,
            metadata: metadata_snapshots,
        } = self
            .library
            .library_snapshot()
            .map_err(|error| error.to_string())?;
        games.retain(|game| !self.missing_local_games.contains(&game.game_id));
        let total_count = i32::try_from(games.len()).unwrap_or(i32::MAX);
        let mut selected = None;
        let mut metadata = None;
        let mut launch_title = None;
        let filters = self.navigation.filters();
        let mut rows = Vec::new();
        let mut patch_games = Vec::new();
        let mut engines = library::Engines::default();
        let mut patch = PatchViewModel {
            total_games: total_count,
            query: self.patch_query.clone(),
            link_filter: self.patch_link_filter.clone(),
            state: self.patch_state_view(),
            ..PatchViewModel::default()
        };
        let versions = self.version_labels(&games, &identities);
        for mut game in games {
            let linked = identities
                .get(&game.game_id)
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            let records = Self::metadata_from_snapshot(
                &game.game_id,
                linked,
                &metadata_snapshots,
                self.effective_primary_metadata_provider(),
            )?;
            let has_metadata = records.iter().any(Option::is_some);
            let title = library::title(&game, &records, locale);
            let detections = self.game_detections(&game.game_id)?;
            engines.add(&game, &detections);
            let emulator = self.recognized_emulator(&game, &detections)?;
            let folder_name = self.game_folder_name(&game);
            let engine_label = self.recognized_engine_label(&game, &detections);
            let emulator_label = emulator
                .as_deref()
                .map(|plugin| self.emulator_label(plugin))
                .unwrap_or_default();
            let candidate_labels: Vec<(&str, String)> = self
                .probe_selection_for_game(&game.game_id)
                .unwrap_or_default()
                .iter()
                .filter(|candidate| self.installed_candidate(candidate))
                .map(|candidate| {
                    (
                        candidate.plugin_id.as_str(),
                        self.emulator_label(&candidate.plugin_id),
                    )
                })
                .collect();
            let pinned = self.pinned_releases.get(&game.game_id);
            let ids: Vec<_> = linked.iter().map(|v| v.remote_id.as_str()).collect();
            let search_ctx = GameSearchContext {
                game: &game,
                records: &records,
                title: &title,
                folder_name: &folder_name,
                linked: &ids,
                pinned: pinned.map(|p| (p.release_id.as_str(), p.title.as_str())),
                detections: &detections,
                engine_label: &engine_label,
                emulator: emulator.as_deref(),
                emulator_label: &emulator_label,
                candidate_labels: &candidate_labels,
            };
            let vndb_linked = Self::vndb_id(linked).is_some();
            let patch_listed = shinki_emu_manager_domain::patches::listed(
                &search_ctx,
                &patch_query_terms,
                &self.patch_link_filter,
                vndb_linked,
            );
            let library_listed = matches_game_query(&search_ctx, &query_terms);
            let is_selected =
                self.navigation.selected_case_id.as_deref() == Some(game.game_id.as_str());
            let patch_selected = self.patch_game_id.as_deref() == Some(game.game_id.as_str());
            if self
                .active
                .as_ref()
                .is_some_and(|active| active.game_id == game.game_id && active.closing.is_none())
            {
                launch_title = Some(title.clone());
            }
            if !is_selected && !patch_selected && !patch_listed && !library_listed {
                continue;
            }
            if title != game.display_title() {
                game.title = title;
            }
            if is_selected {
                metadata = records.into_iter().flatten().next();
                selected = Some((
                    game.clone(),
                    folder_name,
                    detections.clone(),
                    emulator.clone(),
                ));
            }
            let cover_uri = if has_metadata {
                self.data_dir
                    .join("covers")
                    .join(&game.game_id)
                    .to_str()
                    .ok_or("SHINKI_EMU_METADATA_COVER_PATH_UTF8")?
                    .to_owned()
            } else {
                String::new()
            };
            if patch_selected || patch_listed {
                let row = PatchGameViewModel {
                    id: game.game_id.clone(),
                    title: game.display_title().into(),
                    subtitle: self.engine_and_emulator(&game, &detections, emulator.as_deref()),
                    cover_uri: cover_uri.clone(),
                    linked: vndb_linked,
                };
                if patch_selected {
                    (patch.recipes, patch.hint) = self.patch_choices(&game.game_id, linked)?;
                    if let Some(entry) = Self::vndb_id(linked)
                        .and_then(|vn| self.patch_config(&game.game_id, vn))
                        && let Ok(folder) = self.patch_game_path(&game)
                    {
                        patch.state.config_path.clone_from(&entry.path);
                        patch.state.config_sha256.clone_from(&entry.sha256);
                        patch.state.config_folder = dunce::simplified(folder).display().to_string();
                        patch.state.config_exists = folder.join("config.toml").symlink_metadata().is_ok();
                    }
                    patch.game = row.clone();
                }
                if patch_listed {
                    patch_games.push(row);
                }
            }
            if !library_listed {
                continue;
            }
            let stats = play_stats
                .get(&game.game_id)
                .ok_or("SHINKI_EMU_LIBRARY_SNAPSHOT_STATS")?;
            let compatibility_status = self.compatibility_status(&game.game_id, linked);
            let has_core = emulator
                .as_deref()
                .is_some_and(|plugin| self.plugin_available(plugin))
                || self
                    .probe_selection_for_game(&game.game_id)
                    .is_some_and(|choices| {
                        choices
                            .iter()
                            .any(|choice| self.installed_candidate(choice))
                    });
            let (problem, provider_access) =
                self.game_problem(&game, &detections, emulator.as_deref());
            let view = GameView {
                game: &game,
                hits: &detections,
                stats,
                now_ms,
            };
            let card = GameCardViewModel {
                subtitle: self.engine_and_emulator(&game, &detections, emulator.as_deref()),
                version: versions
                    .get(&game.game_id)
                    .map(|(_, label)| label.clone())
                    .unwrap_or_default(),
                cover_uri,
                problem,
                provider_access: provider_access.into(),
                compat: compatibility_status,
                ..Default::default()
            };
            rows.extend(view.card(&filters, !linked.is_empty(), has_core, card));
        }
        if self.navigation.selected_case_id.is_some() && selected.is_none() {
            return Err("SHINKI_EMU_GAME_NOT_FOUND".into());
        }
        let cards = self.navigation.cards(rows);
        let selection = match &selected {
            Some((game, folder_name, detections, emulator)) => {
                let linked = identities
                    .get(&game.game_id)
                    .map(Vec::as_slice)
                    .unwrap_or(&[]);
                let stats = play_stats
                    .get(&game.game_id)
                    .ok_or("SHINKI_EMU_LIBRARY_SNAPSHOT_STATS")?;
                let mut view = self.selection_view(
                    game,
                    metadata.as_ref(),
                    linked,
                    stats,
                    now_ms,
                    locale,
                    (detections, emulator.as_deref()),
                )?;
                view.game.folder_name.clone_from(folder_name);
                view.other_versions = library::other_versions(&versions, &game.game_id);
                view
            }
            None => SelectionViewModel::default(),
        };
        let game_settings = match &selected {
            Some((game, _, _, emulator)) => self.game_settings_view(game, emulator.as_deref())?,
            None => GameSettingsViewModel::default(),
        };
        shinki_emu_manager_domain::patches::sort(&mut patch_games);
        patch.games = patch_games;
        let (prepare_state, prepare_label, can_cancel_prepare) = self.prepare_view();
        let roots: Vec<String> = self
            .library
            .library_roots()
            .map_err(|error| error.to_string())?
            .into_iter()
            .map(|root| root.path)
            .collect();
        let engine_choices = engines.choices(&self.navigation);
        let mut inventory_notice = None;
        let cores = self.cores_model(&mut inventory_notice)?;
        let mut cover_revisions = std::collections::BTreeMap::<String, i64>::new();
        for snapshot in metadata_snapshots.into_values() {
            let revision = cover_revisions
                .entry(snapshot.game_id)
                .or_insert(snapshot.fetched_at_unix_ms);
            *revision = (*revision).max(snapshot.fetched_at_unix_ms);
        }
        Ok(ManagerViewModel {
            app: AppViewModel {
                version: shinki_emu_manager::version().into(),
                build: option_env!("SHINKI_EMU_MANAGER_RUSTC_FINGERPRINT")
                    .unwrap_or("development")
                    .into(),
                appearance: self.appearance_view(),
            },
            network: self.network_view(now_ms),
            self_update: self.self_update_view(),
            library: LibraryViewModel {
                cover_revisions,
                games: cards,
                total_count,
                engine_choices,
                prepare_state: prepare_state.into(),
                prepare_label: prepare_label.into(),
                prepare_detail: self.startup_status(),
                last_scan: self
                    .last_scan
                    .as_ref()
                    .map(|s| s.summary())
                    .unwrap_or_default(),
                prepare_progress: None,
                can_refresh: self.can_refresh_library(),
                can_cancel_prepare,
                ..self.navigation.view()
            },
            selection,
            game_settings,
            patch,
            cores,
            notices: NoticesViewModel {
                priority: inventory_notice,
                items: self.notice_views(),
                snackbar: self.snackbar.view(),
            },
            settings: SettingsViewModel {
                translation_providers: self.translation_provider_views()?,
                translation_enabled: self.translation_enabled,
                models: self.translation_models.clone(),
                translation_status: self.translation_status.clone(),
                translation_test_for: self.translation_test_for.clone(),
                translation_saved: self.translation_saved,
                sensitive_covers: self.sensitive_covers,
                metadata_provider: self.primary_metadata_provider.clone(),
                effective_metadata_provider: self
                    .effective_primary_metadata_provider()
                    .as_str()
                    .into(),
                bangumi_token_saved: self
                    .metadata_tokens
                    .contains_key(MetadataProviderId::Bangumi.as_str()),
                compat_summary: self.compatibility_summary(),
                gamepad_enabled: self.input_mapping.gamepad_enabled,
                deadzone: self.input_mapping.deadzone.as_str().into(),
                mapping_preset: self.input_mapping.preset().into(),
                bindings: view_fields::binding_views(&self.input_mapping),
                roots: roots.clone(),
                excluded: self
                    .library
                    .excluded_games()
                    .map_err(|error| error.to_string())?
                    .into_iter()
                    .map(|game| ExcludedViewModel {
                        id: game.game_id,
                        title: game.title,
                        location: self.display_game_location(&game.location).into(),
                    })
                    .collect(),
            },
            filters: self.filter_view()?,
            session: self.session_view(launch_title)?,
            onboarding: OnboardingViewModel { roots },
            store: self.store.view(),
        })
    }

    fn engine_and_emulator(
        &self,
        game: &GameRecord,
        detections: &[EngineDetection],
        emulator: Option<&str>,
    ) -> String {
        library::subtitle(
            game,
            detections,
            self.launch_candidate_for_game(game, emulator)
                .map(|c| self.emulator_label(&c.plugin_id)),
        )
    }

    fn recognized_engine_label(&self, game: &GameRecord, detections: &[EngineDetection]) -> String {
        library::engine_name(game, detections)
    }

    /// `(vID, label)` for every installed copy whose VNDB work is linked by
    /// another copy too: the pinned release title, or else the install
    /// directory name. Copies of a work installed once have no entry.
    fn version_labels(
        &self,
        games: &[GameRecord],
        identities: &BTreeMap<String, Vec<shinki_emu_manager_core::ExternalIdentityRecord>>,
    ) -> BTreeMap<String, (String, String)> {
        library::versions(games.iter().filter_map(|game| {
            let vn = identities
                .get(&game.game_id)
                .and_then(|linked| Self::vndb_id(linked))?;
            let pinned = self
                .pinned_releases
                .get(&game.game_id)
                .map(|v| v.title.clone());
            Some((
                game.game_id.clone(),
                vn.into(),
                pinned,
                self.game_folder_name(game),
            ))
        }))
    }

    fn game_folder_name(&self, game: &GameRecord) -> String {
        #[cfg(target_os = "android")]
        if shinki_emu_manager::platform::android_tree::is_library_uri(&game.location) {
            return game.title.clone();
        }
        let location = self.display_game_location(&game.location);
        #[cfg(any(
            windows,
            target_os = "macos",
            all(target_os = "linux", not(target_env = "ohos"))
        ))]
        if optical::is_optical(location) {
            return game.title.clone();
        }
        Path::new(location).file_name().map_or_else(
            || game.title.clone(),
            |name| name.to_string_lossy().into_owned(),
        )
    }

    fn selection_view(
        &self,
        game: &GameRecord,
        metadata: Option<&MetadataRecord>,
        linked: &[shinki_emu_manager_core::ExternalIdentityRecord],
        stats: &shinki_emu_manager_core::PlayStats,
        now_ms: i64,
        locale: &str,
        routing: (&[EngineDetection], Option<&str>),
    ) -> Result<SelectionViewModel, String> {
        let history = self
            .library
            .session_history(&game.game_id)
            .map_err(|e| e.to_string())?;
        let (detections, selected_plugin) = routing;
        let candidate = self.launch_candidate_for_game(game, selected_plugin);
        let native_eligible = self.mapped_game_directory(game).is_some();
        #[cfg(target_os = "android")]
        let native_eligible = native_eligible
            || shinki_emu_manager::platform::android_tree::is_library_uri(&game.location);
        let choices = self
            .probe_selection_for_game(&game.game_id)
            .unwrap_or_default();
        let missing_core = native_eligible
            && selected_plugin.map_or_else(
                || !detections.is_empty() && choices.is_empty(),
                |plugin| !self.plugin_available(plugin),
            );
        let (problem, provider_access) = self.game_problem(game, detections, selected_plugin);
        let pinned = self.pinned_releases.get(&game.game_id);
        let info = library::SelectionInfo {
            steam_app_id: self.steam_app_ids.get(&game.game_id).copied(),
            record: metadata,
            vn: Self::vndb_id(linked),
            linked: !linked.is_empty(),
            plugin: selected_plugin,
            emulator: selected_plugin
                .map(|id| self.emulator_label(id))
                .unwrap_or_default(),
            choices: self.emulator_choices(&game.game_id),
            bound: candidate.is_some(),
            missing_core,
            can_open: !self.patch_busy()
                && !self.startup_busy()
                && native_eligible
                && !shinki_emu_patch::is_staging_path(Path::new(&game.location)),
            releases: self
                .releases
                .get(&game.game_id)
                .map(Vec::as_slice)
                .unwrap_or_default(),
            pinned: pinned.map(|r| (r.release_id.as_str(), r.title.as_str())),
            history: &history,
        };
        let mut view = GameView {
            game,
            hits: detections,
            stats,
            now_ms,
        }
        .selection(info, local_time_label);
        view.game.problem = problem;
        view.game.provider_access = provider_access.into();
        let pending = self
            .pending_metadata
            .values()
            .find(|pending| pending.game_id.as_deref() == Some(game.game_id.as_str()));
        let status = self.metadata_status.get(&game.game_id);
        Ok(SelectionViewModel {
            compat: self.compat_view(&game.game_id, linked, now_ms),
            releases_busy: pending.is_some_and(|pending| pending.fetching_releases),
            release_error: match status {
                Some(MetadataStatus::ReleaseError(message)) => message.clone(),
                _ => String::new(),
            },
            bangumi: BangumiViewModel {
                status: self.bangumi_play_status.clone(),
                rating: self.bangumi_rating,
                note: self.bangumi_note.clone(),
            },
            bangumi_summary: tr!("同步需手动点击，不会自动上传。").into(),
            metadata_busy: pending.is_some(),
            metadata_status: status
                .filter(|status| !matches!(status, MetadataStatus::ReleaseError(_)))
                .map(|status| status.text().to_owned())
                .unwrap_or_else(|| std::mem::take(&mut view.metadata_status)),
            metadata_error: matches!(status, Some(MetadataStatus::Error(_))),
            matches: self
                .match_candidates
                .iter()
                .filter(|(_, (game_id, _))| *game_id == game.game_id)
                .map(|(id, (_, record))| {
                    shinki_emu_manager_domain::works::candidate(id, record, locale)
                })
                .collect(),
            ..view
        })
    }

    fn game_settings_view(
        &mut self,
        game: &GameRecord,
        selected_plugin: Option<&str>,
    ) -> Result<GameSettingsViewModel, String> {
        let game_id = game.game_id.as_str();
        let override_mapping = self
            .library
            .game_settings(game_id)
            .map_err(|error| error.to_string())?
            .and_then(|settings| settings.input_mapping);
        let recommended = self
            .recommended_preset(game_id)?
            .map(|preset| preset.summary.clone());
        let configuration_error = self
            .game_configuration_error(game_id, selected_plugin)
            .to_owned();
        let mut configuration_state = if configuration_error.is_empty() {
            self.configuration_state(selected_plugin)
        } else {
            "failed"
        };
        // A loaded implementation has a schema, but this game's imported receipt
        // still needs explicit validation before its settings can be edited.
        let pending_profile = configuration_state == "ready"
            && self
                .library
                .app_state::<BTreeMap<String, String>>(&format!(
                    "pending-patch-configuration:{game_id}"
                ))
                .map_err(|error| error.to_string())?
                .is_some();
        if pending_profile {
            configuration_state = "unprepared";
        }
        Ok(GameSettingsViewModel {
            configuration_state: configuration_state.into(),
            configuration_error,
            render: self.game_render_view(game_id)?,
            fields: if pending_profile {
                Vec::new()
            } else {
                self.game_config_fields(game_id)?
            },
            recommended_available: recommended.is_some(),
            recommended_summary: recommended.unwrap_or_default(),
            ..shinki_emu_manager_domain::lifecycle::game_settings_view(
                game,
                self.emulator_choices(game_id),
                selected_plugin,
                override_mapping.as_ref(),
            )
        })
    }

    fn cores_model(
        &mut self,
        inventory_notice: &mut Option<NoticeViewModel>,
    ) -> Result<CoresViewModel, String> {
        let mut cores = match self.cores_view() {
            Ok(cores) => cores,
            Err(error) => {
                let text = describe_error(&error);
                let id = format!("core-inventory:{}", &sha256_id(&error)[..12]);
                let detail = if error.ends_with(&text.detail) {
                    error
                } else {
                    format!("{}\n{error}", text.detail)
                };
                *inventory_notice = Some(NoticeViewModel {
                    id,
                    severity: "error".into(),
                    title: text.title,
                    detail,
                    code: text.code,
                    core: String::new(),
                });
                CoresViewModel {
                    engines: cores::core_engine_choices(),
                    ..CoresViewModel::default()
                }
            }
        };
        cores.default_configuration_state = self
            .defaults_plugin
            .as_deref()
            .map(|id| self.configuration_state(Some(id)))
            .unwrap_or("unprepared")
            .into();
        cores.default_configuration_error = self
            .defaults_plugin
            .as_deref()
            .and_then(|plugin| self.native_failures.get(plugin))
            .cloned()
            .unwrap_or_default();
        if let Some(plugin) = self.defaults_plugin.clone() {
            cores.default_plugin.clone_from(&plugin);
            cores.default_fields = self.emulator_default_fields(&plugin)?;
            cores.default_render = self.emulator_render_view(&plugin)?;
        }
        Ok(cores)
    }

    fn notice_views(&self) -> Vec<NoticeViewModel> {
        let mut notices = Vec::new();
        for (file, raw) in &self.plugin_errors {
            let text = describe_error(raw);
            notices.push(NoticeViewModel {
                id: format!("core-load:{file}"),
                severity: "error".into(),
                title: text.title,
                detail: text.detail,
                code: text.code,
                core: file.clone(),
            });
        }
        if self.registry.is_ready()
            && !self
                .registry
                .installed()
                .packages()
                .values()
                .any(|package| {
                    package
                        .runtime
                        .implementations
                        .iter()
                        .any(|entry| self.plugin_available(&entry.plugin_id))
                })
        {
            notices.push(NoticeViewModel {
                id: "no-cores".into(),
                severity: "warning".into(),
                title: tr!("没有可用的核心").into(),
                detail: tr!("请在“核心”页安装核心，或使用包含 cores 目录的完整运行包。").into(),
                code: String::new(),
                core: String::new(),
            });
        }
        if !self.diagnostic.is_empty() {
            let text = describe_error(&self.diagnostic);
            notices.push(NoticeViewModel {
                id: format!("diagnostic:{}", &sha256_id(&self.diagnostic)[..12]),
                severity: self.diagnostic_severity.into(),
                title: text.title,
                detail: text.detail,
                code: text.code,
                core: String::new(),
            });
        }
        notices
    }

    fn session_view(&self, launch_title: Option<String>) -> Result<SessionViewModel, String> {
        let active = self
            .active
            .as_ref()
            .filter(|active| active.closing.is_none());
        let launch_title = match (active, launch_title) {
            (Some(_), Some(title)) => title,
            (Some(active), None) => self.game(&active.game_id)?.display_title().into(),
            (None, _) => String::new(),
        };
        Ok(SessionViewModel {
            phase: if active.is_some_and(|active| active.opened) {
                "running"
            } else {
                "opening"
            }
            .into(),
            launch_title,
            launch_game_id: active
                .map(|active| active.game_id.clone())
                .unwrap_or_default(),
            actions: self.session_actions(),
            action_message: self.action_message.clone(),
            action_serial: self.action_serial,
            native_touch: self.input_profile().touch(),
            prefer_touch: self.input_profile().prefer_touch(),
            handles_back: self.input_profile().back(),
            back_serial: self.back_serial,
        })
    }

    /// Launch blocker text and its typed provider state (`GameCardViewModel::provider_access`).
    fn game_problem(
        &self,
        game: &GameRecord,
        detections: &[EngineDetection],
        emulator: Option<&str>,
    ) -> (String, &'static str) {
        if shinki_emu_patch::is_staging_path(Path::new(&game.location)) {
            return (tr!("这是尚未发布的临时目录，不能启动").into(), "");
        }
        if self.patch_busy() {
            return (tr!("文件补丁转换或导入尚未结束，暂不能启动游戏").into(), "");
        }
        #[cfg(any(
            windows,
            target_os = "macos",
            all(target_os = "linux", not(target_env = "ohos"))
        ))]
        let optical = optical::is_optical(&game.location);
        #[cfg(not(any(
            windows,
            target_os = "macos",
            all(target_os = "linux", not(target_env = "ohos"))
        )))]
        let optical = false;
        let Some(path) = self.mapped_game_directory(game) else {
            if optical {
                return (tr!("请重新打开原来的光盘。").into(), "");
            }
            #[cfg(target_os = "android")]
            if shinki_emu_manager::platform::android_tree::is_library_uri(&game.location) {
                return (self.core_problem(game, detections, emulator), "");
            }
            #[cfg(target_os = "android")]
            return (
                super::library::saf_only_problem().into(),
                super::library::provider_access(&game.location),
            );
            #[cfg(not(target_os = "android"))]
            return (tr!("游戏目录当前不可用").into(), "");
        };
        (
            self.mapped_game_problem(game, path, optical, detections, emulator),
            "",
        )
    }

    fn mapped_game_problem(
        &self,
        game: &GameRecord,
        path: &Path,
        optical: bool,
        detections: &[EngineDetection],
        emulator: Option<&str>,
    ) -> String {
        if !optical && !path.is_dir()
            && !(detections.iter().any(EngineDetection::is_media_image)
                && std::fs::symlink_metadata(path).is_ok_and(|meta| meta.is_file()))
        {
            return tr!("游戏目录当前不可用").into();
        }
        self.core_problem(game, detections, emulator)
    }

    fn core_problem(
        &self,
        game: &GameRecord,
        detections: &[EngineDetection],
        emulator: Option<&str>,
    ) -> String {
        if let Some(plugin) = emulator {
            if !self.plugin_available(plugin) {
                return tr!("缺少所选核心，请安装后重启应用").into();
            }
            let error = self.game_configuration_error(&game.game_id, Some(plugin));
            if !error.is_empty() {
                return error.into();
            }
        }
        if self.launch_candidate_for_game(game, emulator).is_some() {
            return String::new();
        }
        match self.startup_state {
            background::StartupState::Waiting | background::StartupState::Loading => {
                tr!("正在读取核心清单…").into()
            }
            background::StartupState::Scanning(_) => tr!("正在扫描资料库…").into(),
            background::StartupState::OwnerFailed(_) => tr!("核心清单不可用，请重启应用").into(),
            background::StartupState::Failed(_) => self.startup_status(),
            background::StartupState::Ready
                if self.probe_selection_for_game(&game.game_id).is_some() =>
            {
                tr!("需要选择模拟器").into()
            }
            background::StartupState::Ready if !detections.is_empty() => {
                tr!("已识别引擎，缺少兼容核心").into()
            }
            background::StartupState::Ready => tr!("未识别到可用的模拟器").into(),
        }
    }

    pub(super) fn input_profile(&self) -> shinki_emu_input::Profile {
        self.active
            .as_ref()
            .filter(|a| a.opened && a.closing.is_none())
            .map(|a| a.input)
            .unwrap_or_default()
    }

    fn session_actions(&self) -> Vec<EngineActionViewModel> {
        let Some(active) = self
            .active
            .as_ref()
            .filter(|active| active.closing.is_none())
        else {
            return Vec::new();
        };
        let Some(plugin_id) = self
            .candidates
            .get(&active.game_id)
            .map(|candidate| candidate.plugin_id.as_str())
        else {
            return Vec::new();
        };
        self.registry
            .core_metadata()
            .find(|meta| meta.descriptor.plugin_id == plugin_id)
            .map(|meta| {
                meta.menu
                    .iter()
                    .map(|item| {
                        shinki_emu_manager_domain::lifecycle::engine_action(
                            item.control,
                            &item.label,
                            item.icon,
                        )
                    })
                    .collect()
            })
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shinki_emu_manager_core::{
        ExternalIdentityRecord, MetadataSnapshotRecord, MetadataSnapshotState,
    };
    use shinki_emu_metadata::LocalizedTitle;
    use shinki_emu_probe::detection::EngineDetection;

    fn sample_controller() -> (tempfile::TempDir, ShinkiEmuManagerController) {
        let root = tempfile::tempdir().unwrap();
        let mut app = ShinkiEmuManagerController::open_library(
            root.path().into(),
            FrameMailbox::new(),
            Vec::new(),
        )
        .unwrap();

        let game_a = GameRecord {
            game_id: "game-clannad".into(),
            title: "CLANNAD_Folder".into(),
            user_title: None,
            location: root.path().join("Key_CLANNAD_HD").to_string_lossy().into(),
            family_id: Some("siglus".into()),
            content_fingerprint: None,
            added_at_unix_ms: 1_700_000_000_000,
        };
        let game_b = GameRecord {
            game_id: "game-mystery".into(),
            title: "Mystery Novel".into(),
            user_title: None,
            location: root.path().join("MysteryDir").to_string_lossy().into(),
            family_id: None,
            content_fingerprint: None,
            added_at_unix_ms: 1_700_000_001_000,
        };
        app.library.add_game(&game_a).unwrap();
        app.library.add_game(&game_b).unwrap();

        app.library
            .set_app_state(
                "recognition:game-clannad",
                &vec![EngineDetection {
                    disc_id: None,
                    family_id: "siglus".into(),
                    format: "siglus-pck".into(),
                    declared: None,
                }],
            )
            .unwrap();
        let identity = ExternalIdentityRecord {
            game_id: "game-clannad".into(),
            provider: MetadataProviderId::Vndb.as_str().into(),
            remote_id: "v4".into(),
            provenance: "test".into(),
            linked_at_unix_ms: 1_700_000_002_000,
        };
        let metadata = MetadataRecord {
            provider: MetadataProviderId::Vndb,
            remote_id: "v4".into(),
            title: "CLANNAD".into(),
            alternate_titles: vec!["クラナド".into()],
            localized_titles: vec![LocalizedTitle {
                language: "zh-Hans".into(),
                title: "团子大家族".into(),
                official: false,
                main: false,
            }],
            developers: vec!["Key".into()],
            release_date: Some("2004-04-28".into()),
            platforms: vec!["Windows".into()],
            description: None,
            tags: vec!["Nakige".into(), "Drama".into()],
            engine: Some("RealLive".into()),
            cover: None,
            sensitive: false,
        };
        let snapshot = MetadataSnapshotRecord {
            game_id: "game-clannad".into(),
            provider: MetadataProviderId::Vndb.as_str().into(),
            remote_id: "v4".into(),
            metadata_json: serde_json::to_string(&metadata).unwrap(),
            fetched_at_unix_ms: 1_700_000_003_000,
            state: MetadataSnapshotState::Fresh,
        };
        app.library
            .save_work_association("game-clannad", &[(identity, Some(snapshot))], true, false)
            .unwrap();
        app.pinned_releases.insert(
            "game-clannad".into(),
            GameRelease {
                release_id: "r12345".into(),
                title: "Full Voice Edition".into(),
            },
        );
        let session_id = app
            .library
            .start_play_session("game-clannad", 1_700_000_010_000)
            .unwrap();
        app.library
            .end_play_session(&session_id, 1_700_000_190_000, PlaySessionEndReason::Leave)
            .unwrap();

        (root, app)
    }

    #[test]
    fn sqlite_and_document_hosts_render_the_same_library_and_selection() {
        use serde_json::json;
        use shinki_emu_manager_core::RenderSupport;
        use shinki_emu_manager_domain::documents;
        let (_root, mut app) = sample_controller();
        let snapshot = app.library.library_snapshot().unwrap();
        let mut games = Vec::new();
        for game in &snapshot.games {
            let id = &game.game_id;
            let hits = app.game_detections(id).unwrap();
            let rows = ShinkiEmuManagerController::metadata_from_snapshot(
                id,
                snapshot
                    .identities
                    .get(id)
                    .map(Vec::as_slice)
                    .unwrap_or_default(),
                &snapshot.metadata,
                MetadataProviderId::Vndb,
            )
            .unwrap();
            let stats = app.library.play_stats(id).unwrap();
            let pin = app.pinned_releases.get(id);
            let record = rows.into_iter().flatten().next();
            let releases = pin
                .map(|r| vec![json!({"release_id":r.release_id,"title":r.title,"platforms":[]})])
                .unwrap_or_default();
            games.push(json!({
                "name":app.game_folder_name(game),"id":id,"hits":hits,"added":game.added_at_unix_ms,"relative":game.location,
                "time":stats.last_played_unix_ms,"duration":stats.total_duration_ms,"sessions":stats.session_count,
                "history":app.library.session_history(id).unwrap(),
                "metadata":{"record":record,"vn":record.as_ref().map(|r|&r.remote_id),
                    "pinned":pin.map(|r|&r.release_id),"releases":releases}
            }));
        }
        let canvas = RenderSupport {
            min: (1, 1),
            max: (4096, 4096),
            default: None,
            preserve_aspect: false,
        };
        let document = json!({"installed":[],"sources":[],"games":games,"options":{},"now":unix_time_ms().unwrap()});
        app.navigation.select("game-clannad");
        for query in [
            "key siglus",
            "クラナド nakige",
            "Key_CLANNAD_HD v4",
            "r12345 full voice",
            "团子 siglus",
            "unmatched",
        ] {
            let native = app.search(query).unwrap();
            let mut web = ManagerViewModel::default();
            documents::project(
                &document,
                &app.navigation,
                &mut web,
                &canvas,
                "wasm32-unknown-unknown",
                None,
                local_time_label,
            )
            .unwrap();
            let ids = |model: &ManagerViewModel| {
                model
                    .library
                    .games
                    .iter()
                    .map(|g| {
                        (
                            g.id.clone(),
                            g.title.clone(),
                            g.subtitle.clone(),
                            g.play_time.clone(),
                        )
                    })
                    .collect::<Vec<_>>()
            };
            assert_eq!(ids(&native), ids(&web), "query={query}");
            assert_eq!(native.library.engine_choices, web.library.engine_choices);
            assert_eq!(native.selection.game.title, web.selection.game.title);
            assert_eq!(native.selection.game.aliases, web.selection.game.aliases);
            assert_eq!(native.selection.history, web.selection.history);
            assert_eq!(
                native.selection.pinned_release,
                web.selection.pinned_release
            );
            assert_eq!(native.selection.releases, web.selection.releases);
        }
    }

    #[test]
    fn full_field_multi_term_search_matches_metadata_engine_folder_and_ids() {
        let (_root, mut app) = sample_controller();
        for query in [
            "key siglus",
            "クラナド nakige",
            "Key_CLANNAD_HD v4",
            "r12345 full voice",
            "团子 siglus",
        ] {
            let view = app.search(query).unwrap();
            assert_eq!(view.library.total_count, 2, "query={query}");
            assert_eq!(view.library.games.len(), 1, "query={query}");
            assert_eq!(view.library.games[0].id, "game-clannad", "query={query}");
        }

        let miss = app.search("key unrecognized-token").unwrap();
        assert!(miss.library.games.is_empty());
        assert_eq!(miss.library.total_count, 2);
    }

    #[test]
    fn library_filters_narrow_games_and_preserve_engine_choices() {
        let (_root, mut app) = sample_controller();

        let by_engine = app.set_engine_filter("siglus").unwrap();
        assert_eq!(by_engine.library.games.len(), 1);
        assert_eq!(by_engine.library.games[0].id, "game-clannad");
        assert_eq!(by_engine.library.active_filter_count, 1);
        assert!(
            by_engine
                .library
                .engine_choices
                .iter()
                .any(|c| c.id == "siglus")
                && by_engine
                    .library
                    .engine_choices
                    .iter()
                    .any(|c| c.id == "unrecognized"),
            "engine_choices should include every engine present in the library even while filtered"
        );

        let unrec = app.set_engine_filter("unrecognized").unwrap();
        assert_eq!(unrec.library.games.len(), 1);
        assert_eq!(unrec.library.games[0].id, "game-mystery");

        app.reset_library_filters().unwrap();
        let linked = app.set_metadata_filter("linked").unwrap();
        assert_eq!(linked.library.games.len(), 1);
        assert_eq!(linked.library.games[0].id, "game-clannad");

        let unlinked = app.set_metadata_filter("unlinked").unwrap();
        assert_eq!(unlinked.library.games.len(), 1);
        assert_eq!(unlinked.library.games[0].id, "game-mystery");

        app.reset_library_filters().unwrap();
        let played = app.set_play_status_filter("played").unwrap();
        assert_eq!(played.library.games.len(), 1);
        assert_eq!(played.library.games[0].id, "game-clannad");

        let unplayed = app.set_play_status_filter("unplayed").unwrap();
        assert_eq!(unplayed.library.games.len(), 1);
        assert_eq!(unplayed.library.games[0].id, "game-mystery");

        let playability = app.set_playability_filter("unrecognized").unwrap();
        assert_eq!(playability.library.games.len(), 1);
        assert_eq!(playability.library.games[0].id, "game-mystery");
        assert_eq!(playability.library.active_filter_count, 2);

        let reset = app.reset_library_filters().unwrap();
        assert_eq!(reset.library.games.len(), 2);
        assert_eq!(reset.library.active_filter_count, 0);
        assert!(reset.library.query.is_empty());

        assert!(app.set_engine_filter("not-a-real-engine").is_err());
        assert!(app.set_playability_filter("bogus").is_err());
        assert!(app.set_metadata_filter("bogus").is_err());
        assert!(app.set_play_status_filter("bogus").is_err());
    }

    #[test]
    fn patch_step_supports_full_field_search_and_link_filter() {
        let (_root, mut app) = sample_controller();
        let view = app.search_patch_games("key siglus").unwrap();
        assert_eq!(view.patch.total_games, 2);
        assert_eq!(view.patch.games.len(), 1);
        assert_eq!(view.patch.games[0].id, "game-clannad");

        app.search_patch_games("").unwrap();
        let linked = app.set_patch_link_filter("linked").unwrap();
        assert_eq!(linked.patch.games.len(), 1);
        assert_eq!(linked.patch.games[0].id, "game-clannad");

        let unlinked = app.set_patch_link_filter("unlinked").unwrap();
        assert_eq!(unlinked.patch.games.len(), 1);
        assert_eq!(unlinked.patch.games[0].id, "game-mystery");
        assert!(app.set_patch_link_filter("invalid").is_err());
    }
}
