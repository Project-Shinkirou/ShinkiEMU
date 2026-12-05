use super::*;
use shinki_emu_manager_core::detection::EngineDetection;
use shinki_emu_manager_ui_slint::tr;
use shinki_emu_manager_ui_slint::{
    AppViewModel, BangumiViewModel, ChoiceViewModel, CoresViewModel, EngineActionViewModel,
    ExcludedViewModel, GameCardViewModel, GameSettingsViewModel, LibraryViewModel, MatchViewModel,
    NoticeViewModel, NoticesViewModel, OnboardingViewModel, PatchGameViewModel, PatchViewModel,
    PlaySessionViewModel, ReleaseViewModel, SelectedGameViewModel, SelectionViewModel,
    SessionViewModel, SettingsViewModel, describe_error,
};

impl ShinkiEmuManagerController {
    pub(super) fn model(&mut self) -> Result<ManagerViewModel, String> {
        let now_ms = unix_time_ms()?;
        let locale = shinki_emu_manager_ui_slint::i18n::current().id();
        let query = self.search_query.trim();
        let patch_query = self.patch_query.trim();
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
        let mut selected = None;
        let mut metadata = None;
        let mut launch_title = None;
        let mut rows = Vec::new();
        let mut patch_games = Vec::new();
        let mut patch = PatchViewModel {
            query: self.patch_query.clone(),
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
            let title = game
                .user_title
                .as_deref()
                .or_else(|| {
                    records
                        .iter()
                        .flatten()
                        .find_map(|record| record.localized_title(locale))
                })
                .or_else(|| {
                    records
                        .iter()
                        .flatten()
                        .map(|record| record.title.as_str())
                        .find(|title| !title.trim().is_empty())
                })
                .unwrap_or(&game.title);
            let matches = |query| matches_game_title(&game, &records, title, query);
            let patch_listed = matches(patch_query);
            let library_listed = matches(query);
            let selected_folder = (self.selected_case_id.as_deref() == Some(game.game_id.as_str()))
                .then(|| self.game_folder_name(&game));
            let patch_selected = self.patch_game_id.as_deref() == Some(game.game_id.as_str());
            if self
                .active
                .as_ref()
                .is_some_and(|active| active.game_id == game.game_id && active.closing.is_none())
            {
                launch_title = Some(title.to_owned());
            }
            if selected_folder.is_none() && !patch_selected && !patch_listed && !library_listed {
                continue;
            }
            let detections = self.game_detections(&game.game_id)?;
            let emulator = self.recognized_emulator(&game, &detections)?;
            if title != game.display_title() {
                game.title = title.to_owned();
            }
            if let Some(folder_name) = selected_folder {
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
                    linked: Self::vndb_id(linked).is_some(),
                };
                if patch_selected {
                    (patch.recipes, patch.hint) = self.patch_choices(&game.game_id, linked)?;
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
            if self.compatibility_filter != "all"
                && (self.compatibility_filter == "unknown" && !compatibility_status.is_empty()
                    || self.compatibility_filter != "unknown"
                        && self.compatibility_filter != compatibility_status)
            {
                continue;
            }
            rows.push((
                game,
                stats.total_duration_ms,
                stats.last_played_unix_ms,
                cover_uri,
                compatibility_status,
                detections,
                emulator,
            ));
        }
        match self.library_sort.as_str() {
            "recent" => rows.sort_by(|left, right| {
                right
                    .2
                    .unwrap_or(i64::MIN)
                    .cmp(&left.2.unwrap_or(i64::MIN))
                    .then_with(|| {
                        left.0
                            .display_title()
                            .to_ascii_lowercase()
                            .cmp(&right.0.display_title().to_ascii_lowercase())
                    })
            }),
            "play_time" => rows.sort_by(|left, right| {
                right
                    .1
                    .cmp(&left.1)
                    .then_with(|| left.0.game_id.cmp(&right.0.game_id))
            }),
            _ => rows.sort_by(|left, right| {
                left.0
                    .display_title()
                    .to_ascii_lowercase()
                    .cmp(&right.0.display_title().to_ascii_lowercase())
                    .then_with(|| left.0.game_id.cmp(&right.0.game_id))
            }),
        }
        if self.selected_case_id.is_some() && selected.is_none() {
            return Err("SHINKI_EMU_GAME_NOT_FOUND".into());
        }
        let cards = rows
            .into_iter()
            .map(
                |(
                    game,
                    duration_ms,
                    last_played_ms,
                    cover_uri,
                    compatibility_status,
                    detections,
                    emulator,
                )| {
                    let (problem, provider_access) =
                        self.game_problem(&game, &detections, emulator.as_deref());
                    GameCardViewModel {
                        subtitle: self.engine_and_emulator(&game, &detections, emulator.as_deref()),
                        version: versions
                            .get(&game.game_id)
                            .map(|(_, label)| label.clone())
                            .unwrap_or_default(),
                        title: game.display_title().into(),
                        id: game.game_id,
                        cover_uri,
                        ready: problem.is_empty(),
                        problem,
                        provider_access: provider_access.into(),
                        play_time: human_duration(duration_ms),
                        last_played: last_played_ms
                            .map(|value| human_relative(value, now_ms))
                            .unwrap_or_default(),
                        compat: compatibility_status,
                    }
                },
            )
            .collect();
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
                if let Some((vn_id, _)) = versions.get(&game.game_id) {
                    view.other_versions = versions
                        .iter()
                        .filter(|(id, (other, _))| other == vn_id && *id != &game.game_id)
                        .map(|(id, (_, label))| ChoiceViewModel {
                            id: id.clone(),
                            label: label.clone(),
                        })
                        .collect();
                }
                view
            }
            None => SelectionViewModel::default(),
        };
        let game_settings = match &selected {
            Some((game, _, _, emulator)) => self.game_settings_view(game, emulator.as_deref())?,
            None => GameSettingsViewModel::default(),
        };
        patch_games.sort_by(|left, right| {
            left.title
                .to_ascii_lowercase()
                .cmp(&right.title.to_ascii_lowercase())
                .then_with(|| left.id.cmp(&right.id))
        });
        patch.games = patch_games;
        let (prepare_state, prepare_label, can_cancel_prepare) = self.prepare_view();
        let roots: Vec<String> = self
            .library
            .library_roots()
            .map_err(|error| error.to_string())?
            .into_iter()
            .map(|root| root.path)
            .collect();
        let mut inventory_notice = None;
        let cores = self.cores_model(&mut inventory_notice)?;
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
                games: cards,
                query: self.search_query.clone(),
                sort: self.library_sort.clone(),
                compat_filter: self.compatibility_filter.clone(),
                prepare_state: prepare_state.into(),
                prepare_label: prepare_label.into(),
                prepare_detail: self.startup_status(),
                prepare_progress: None,
                can_refresh: self.can_refresh_library(),
                can_cancel_prepare,
                selected_id: self.selected_case_id.clone().unwrap_or_default(),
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
        let engine = self.recognized_engine_label(game, detections);
        match self.launch_candidate_for_game(game, emulator) {
            Some(candidate) => format!("{engine} · {}", self.emulator_label(&candidate.plugin_id)),
            None => engine,
        }
    }

    fn recognized_engine_label(&self, game: &GameRecord, detections: &[EngineDetection]) -> String {
        if let Some(family) = recognized_family(game, detections) {
            return self.engine_label(family);
        }
        if detections.is_empty() {
            return tr!("未识别引擎").into();
        }
        detections
            .iter()
            .map(|item| self.engine_label(&item.family_id))
            .collect::<Vec<_>>()
            .join(" / ")
    }

    /// `(vID, label)` for every installed copy whose VNDB work is linked by
    /// another copy too: the pinned release title, or else the install
    /// directory name. Copies of a work installed once have no entry.
    fn version_labels(
        &self,
        games: &[GameRecord],
        identities: &BTreeMap<String, Vec<shinki_emu_manager_core::ExternalIdentityRecord>>,
    ) -> BTreeMap<String, (String, String)> {
        let mut works: BTreeMap<&str, Vec<&GameRecord>> = BTreeMap::new();
        for game in games {
            if let Some(vn_id) = identities
                .get(&game.game_id)
                .and_then(|linked| Self::vndb_id(linked))
            {
                works.entry(vn_id).or_default().push(game);
            }
        }
        let mut labels = BTreeMap::new();
        for (vn_id, copies) in works.into_iter().filter(|(_, copies)| copies.len() > 1) {
            for game in copies {
                let location = self.display_game_location(&game.location);
                let label = match self.pinned_releases.get(&game.game_id) {
                    Some(release) if !release.title.is_empty() => release.title.clone(),
                    #[cfg(target_os = "android")]
                    _ if shinki_emu_manager::platform::android_tree::is_library_uri(
                        &game.location,
                    ) =>
                    {
                        game.title.clone()
                    }
                    _ => Path::new(location).file_name().map_or_else(
                        || location.to_owned(),
                        |name| name.to_string_lossy().into_owned(),
                    ),
                };
                labels.insert(game.game_id.clone(), (vn_id.to_owned(), label));
            }
        }
        labels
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
            .map_err(|error| error.to_string())?
            .into_iter()
            .map(|session| PlaySessionViewModel {
                started: local_time_label(session.start_unix_ms),
                duration: human_duration(session.duration_ms),
                ended_by: match session.ended_by {
                    Some(PlaySessionEndReason::Leave) => tr!("返回游戏库").into(),
                    Some(PlaySessionEndReason::Finished) => tr!("游戏已结束").into(),
                    Some(PlaySessionEndReason::Shutdown) => tr!("关闭程序").into(),
                    Some(PlaySessionEndReason::Crash) => tr!("异常结束").into(),
                    None => tr!("进行中").into(),
                },
            })
            .collect();
        let (detections, selected_plugin) = routing;
        let candidate = self.launch_candidate_for_game(game, selected_plugin);
        let native_eligible = self.mapped_game_directory(game).is_some();
        let choices = self
            .probe_selection_for_game(&game.game_id)
            .unwrap_or_default();
        let engine_id = recognized_family(game, detections);
        let missing_core = native_eligible
            && selected_plugin.map_or_else(
                || !detections.is_empty() && choices.is_empty(),
                |plugin| !self.plugin_available(plugin),
            );
        let (problem, provider_access) = self.game_problem(game, detections, selected_plugin);
        let joined = |values: &[String]| values.join(", ");
        let releases = self.release_views(&game.game_id);
        let pinned = self.pinned_releases.get(&game.game_id);
        let release_title = pinned.map_or("", |pin| {
            releases
                .iter()
                .find(|release| release.release_id == pin.release_id)
                .map(|release| release.title.trim())
                .filter(|title| !title.is_empty())
                .unwrap_or_else(|| pin.title.trim())
        });
        let pending = self
            .pending_metadata
            .values()
            .find(|pending| pending.game_id.as_deref() == Some(game.game_id.as_str()));
        let status = self.metadata_status.get(&game.game_id);
        Ok(SelectionViewModel {
            vndb_id: Self::vndb_id(linked).unwrap_or_default().into(),
            has_work_link: !linked.is_empty(),
            game: SelectedGameViewModel {
                id: game.game_id.clone(),
                title: game.display_title().into(),
                folder_name: String::new(),
                release_title: release_title.into(),
                engine: self.recognized_engine_label(game, detections),
                engine_id: engine_id.unwrap_or_default().into(),
                emulator: selected_plugin
                    .map(|id| self.emulator_label(id))
                    .unwrap_or_default(),
                emulator_id: selected_plugin.unwrap_or_default().into(),
                launchable: !self.patch_busy()
                    && !self.startup_busy()
                    && native_eligible
                    && !shinki_emu_patch::is_staging_path(Path::new(&game.location))
                    && candidate.is_some(),
                missing_core,
                problem,
                provider_access: provider_access.into(),
                play_time: human_duration(stats.total_duration_ms),
                last_played: stats
                    .last_played_unix_ms
                    .map(|value| human_relative(value, now_ms))
                    .unwrap_or_default(),
                developer: metadata
                    .map(|record| joined(&record.developers))
                    .unwrap_or_default(),
                release_date: metadata
                    .and_then(|record| record.release_date.clone())
                    .unwrap_or_default(),
                platforms: metadata
                    .map(|record| joined(&record.platforms))
                    .unwrap_or_default(),
                description: metadata
                    .and_then(|record| record.description.clone())
                    .unwrap_or_default(),
                tags: metadata
                    .map(|record| joined(&record.tags))
                    .unwrap_or_default(),
                aliases: metadata
                    .map(|record| joined(&record.alternate_titles))
                    .unwrap_or_default(),
            },
            emulator_choices: if choices.len() > 1 || candidate.is_none() {
                self.emulator_choices(&game.game_id)
            } else {
                Vec::new()
            },
            compat: self.compat_view(&game.game_id, linked, now_ms),
            releases,
            pinned_release: pinned
                .map(|release| release.release_id.clone())
                .unwrap_or_default(),
            releases_busy: pending.is_some_and(|pending| pending.fetching_releases),
            release_error: match status {
                Some(MetadataStatus::ReleaseError(message)) => message.clone(),
                _ => String::new(),
            },
            other_versions: Vec::new(),
            history,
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
                .or_else(|| {
                    metadata.map(|record| {
                        tr!(
                            "已关联 {provider}：{title}",
                            provider = record.provider.as_str(),
                            title = record.localized_title(locale).unwrap_or(&record.title)
                        )
                    })
                })
                .unwrap_or_default(),
            metadata_error: matches!(status, Some(MetadataStatus::Error(_))),
            matches: self
                .match_candidates
                .iter()
                .filter(|(_, (game_id, _))| *game_id == game.game_id)
                .map(|(candidate_id, (_, record))| MatchViewModel {
                    id: candidate_id.clone(),
                    provider: record.provider.as_str().into(),
                    title: record
                        .localized_title(locale)
                        .unwrap_or(&record.title)
                        .to_owned(),
                    aliases: record.alternate_titles.join(" / "),
                    release_date: record.release_date.clone().unwrap_or_default(),
                    developer: record.developers.join(" / "),
                })
                .collect(),
        })
    }

    fn release_views(&self, game_id: &str) -> Vec<ReleaseViewModel> {
        let mut releases: Vec<_> = self
            .releases
            .get(game_id)
            .into_iter()
            .flatten()
            .map(|release| ReleaseViewModel {
                release_id: release.release_id.clone(),
                title: release.title.clone().unwrap_or_default(),
                platforms: release.platforms.clone(),
                released: release.released.clone(),
            })
            .collect();
        // Older persisted pins contain only an id and, since schema 7, a title.
        if let Some(pinned) = self.pinned_releases.get(game_id)
            && !releases
                .iter()
                .any(|release| release.release_id == pinned.release_id)
        {
            releases.push(ReleaseViewModel {
                release_id: pinned.release_id.clone(),
                title: pinned.title.clone(),
                ..Default::default()
            });
        }
        releases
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
            game_id: game_id.into(),
            title: game.display_title().into(),
            emulator_choices: self.emulator_choices(game_id),
            configuration_state: configuration_state.into(),
            configuration_error,
            emulator_id: selected_plugin.unwrap_or_default().into(),
            render: self.game_render_view(game_id)?,
            fields: if pending_profile {
                Vec::new()
            } else {
                self.game_config_fields(game_id)?
            },
            recommended_available: recommended.is_some(),
            recommended_summary: recommended.unwrap_or_default(),
            input_override: override_mapping.is_some(),
            bindings: override_mapping
                .as_ref()
                .map(view_fields::binding_views)
                .unwrap_or_default(),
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
            return (
                library::saf_only_problem().into(),
                library::provider_access(&game.location),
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
        if !optical && !path.is_dir() {
            return tr!("游戏目录当前不可用").into();
        }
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
                    .map(|item| EngineActionViewModel {
                        control: item.control as i32,
                        label: item.label.clone(),
                        icon: menu_icon_name(item.icon).into(),
                    })
                    .collect()
            })
            .unwrap_or_default()
    }
}

fn recognized_family<'a>(
    game: &'a GameRecord,
    detections: &'a [EngineDetection],
) -> Option<&'a str> {
    game.family_id
        .as_deref()
        .filter(|family| detections.iter().any(|hit| hit.family_id == *family))
        .or_else(|| match detections {
            [hit] => Some(hit.family_id.as_str()),
            _ => None,
        })
}

fn matches_game_title(
    game: &GameRecord,
    records: &[Option<MetadataRecord>],
    title: &str,
    query: &str,
) -> bool {
    let contains = |text: &str| {
        text.as_bytes()
            .windows(query.len())
            .any(|part| part.eq_ignore_ascii_case(query.as_bytes()))
    };
    query.is_empty()
        || contains(title)
        || (title != game.title && contains(&game.title))
        || contains(&game.game_id)
        || records.iter().flatten().any(|record| {
            contains(&record.title)
                || record.alternate_titles.iter().any(|alias| contains(alias))
                || record
                    .localized_titles
                    .iter()
                    .any(|entry| contains(&entry.title))
        })
}

fn menu_icon_name(icon: u32) -> &'static str {
    match icon {
        shinki_emu_abi::MENU_ICON_QUICK_SAVE => "quick-save",
        shinki_emu_abi::MENU_ICON_QUICK_LOAD => "quick-load",
        shinki_emu_abi::MENU_ICON_SAVE => "save",
        shinki_emu_abi::MENU_ICON_LOAD => "load",
        shinki_emu_abi::MENU_ICON_AUTO => "auto",
        shinki_emu_abi::MENU_ICON_SKIP => "skip",
        shinki_emu_abi::MENU_ICON_BACKLOG => "backlog",
        shinki_emu_abi::MENU_ICON_SETTINGS => "settings",
        _ => "generic",
    }
}
