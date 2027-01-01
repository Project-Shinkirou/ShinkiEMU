//! Projection of a transactional document snapshot into the shared Slint model.
//! No I/O or UI event loop access. File handles belong to the storage driver.
use super::*;
use serde_json::Value;
use shinki_emu_manager_ui_slint::*;
use shinki_emu_metadata::{
    CompatibilityDatabase, PresetDatabase, parse_compatibility_database, parse_preset_database,
};
fn string(v: &Value, k: &str) -> String {
    v[k].as_str().unwrap_or_default().to_string()
}
pub struct Catalog {
    pub patches: Option<shinki_emu_metadata::PatchCatalog>,
    compatibility: CompatibilityDatabase,
    presets: PresetDatabase,
}
impl Catalog {
    pub fn parse(compat: &[u8], presets: &[u8]) -> Result<Self, String> {
        Ok(Self {
            patches: None,
            compatibility: parse_compatibility_database(compat).map_err(|e| e.to_string())?,
            presets: parse_preset_database(presets).map_err(|e| e.to_string())?,
        })
    }
}
pub fn game_view(
    record: &GameRecord,
    game: &Value,
    choices: &[ChoiceViewModel],
    plugin: Option<&str>,
    specs: &Value,
    installed: &[RuntimeRelease],
    canvas: &RenderSupport,
    defaults: &Value,
) -> Result<GameSettingsViewModel, String> {
    let work = persistence::work_settings(game)?;
    let settings = persistence::settings(game);
    let package = installed.iter().find(|r| {
        r.runtime
            .implementations
            .iter()
            .any(|i| Some(i.plugin_id.as_str()) == plugin)
    });
    let spec = package.map(|p| &specs[&p.plugin_id]);
    let fields = fields_for(
        spec,
        &settings,
        &defaults[plugin.unwrap_or_default()]["settings"],
    );
    Ok(GameSettingsViewModel {
        fields,
        configuration_state: if plugin.is_some() {
            "ready"
        } else if !choices.is_empty() {
            "selection-required"
        } else {
            "missing-core"
        }
        .into(),
        render: render::render_view(
            Some(canvas),
            work.render.as_ref(),
            work.last_surface.as_ref(),
            true,
        ),
        ..lifecycle::game_settings_view(
            record,
            choices.to_vec(),
            plugin,
            work.input_mapping.as_ref(),
        )
    })
}

pub fn project(
    v: &Value,
    nav: &LibraryController,
    model: &mut ManagerViewModel,
    canvas: &RenderSupport,
    target: &str,
    catalog: Option<&Catalog>,
    local_time: impl Fn(i64) -> String,
) -> Result<BTreeMap<String, Vec<String>>, String> {
    let release = |v: &Value| -> Option<RuntimeRelease> {
        let row: RuntimeRelease = serde_json::from_value(v.clone()).ok()?;
        row.validate().ok()?;
        matches_target(&row, target).then_some(row)
    };
    let core_title = |id: &str, fallback: &str| {
        v["sources"].as_array().into_iter().flatten()
            .find(|s| s["id"] == v["origins"][id])
            .and_then(|s| s["titles"][id].as_str())
            .unwrap_or(fallback).to_owned()
    };
    let mut posters = BTreeMap::new();
    let locale = i18n::current().id();
    let opts = &v["options"];
    let sensitive = opts["sensitive"] == true;
    model.settings.sensitive_covers = sensitive;
    model.settings.metadata_provider = opts["provider"].as_str().unwrap_or("auto").into();
    model.settings.effective_metadata_provider = works::primary(&model.settings.metadata_provider)
        .as_str()
        .into();
    model.settings.roots = serde_json::from_value(v["roots"].clone()).unwrap_or_default();
    model.onboarding.roots = model.settings.roots.clone();
    model.network.syncing = v["syncing"] == true;
    model.network.sync_status = string(v, "syncStatus");
    model.network.source = shinki_emu_metadata::OFFICIAL_CORE_REPOSITORY.into();
    if let Some(db) = catalog {
        model.settings.compat_summary = format!(
            "{} · {} / {}",
            tr!("兼容性数据"),
            db.compatibility.entries.len(),
            db.presets.entries.len()
        );
    }
    let installed = v["installed"]
        .as_array()
        .ok_or("invalid inventory")?
        .iter()
        .filter_map(release)
        .collect::<Vec<_>>();

    model.library = nav.view();
    let library = &mut model.library;
    if let Some(scan) = v.get("scan").filter(|s| s.is_object()) {
        let directories = scan["checked"].as_u64().unwrap_or_default();
        let games = scan["found"].as_u64().unwrap_or_default();
        library.prepare_state = "importing".into();
        library.can_cancel_prepare = true;
        library.prepare_detail = import_progress(directories as usize, games as usize);
    }
    library.can_refresh = !model.settings.roots.is_empty() && library.prepare_state != "importing";
    library.last_scan = string(&v, "lastScan");
    let terms = parse_search_terms(&library.query);
    let filters = nav.filters();
    let mut rows = Vec::new();
    let mut engines = library::Engines::default();
    let patch = &mut model.patch;
    let state = &v["patch"];
    patch.query = patches::query(state["query"].as_str().unwrap_or_default())?;
    patch.link_filter = patches::filter(state["filter"].as_str().unwrap_or("all"))?;
    let patch_terms = parse_search_terms(&patch.query);
    patch.state = patch_state(state);
    let games = v["games"].as_array().ok_or("invalid library")?;
    let versions = library::versions(games.iter().filter(|g| g["excluded"] != true).filter_map(
        |g| {
            let m = &g["metadata"];
            let vn = m["vn"].as_str()?;
            let label = m["releases"]
                .as_array()?
                .iter()
                .find(|r| r["release_id"] == m["pinned"])
                .and_then(|r| r["title"].as_str());
            Some((
                string(g, "id"),
                vn.into(),
                label.map(str::to_owned),
                string(g, "name"),
            ))
        },
    ));
    for game in games {
        if game["excluded"] == true {
            model.settings.excluded.push(ExcludedViewModel {
                id: string(game, "id"),
                title: string(game, "name"),
                location: string(game, "relative"),
            });
            continue;
        }
        library.total_count += 1;
        let hits = serde_json::from_value::<Vec<EngineDetection>>(game["hits"].clone())
            .unwrap_or_default();
        let candidates = lifecycle::installed_choices(&hits, &installed);
        let selected = lifecycle::resolve_installed(
            &candidates,
            &installed,
            game["work"]["emulator_id"].as_str(),
            game["family"].as_str(),
        );
        let plugin = selected.as_ref().map(|c| c.plugin_id.as_str());
        let id = string(game, "id");
        let folder = string(game, "name");
        let mut work = works::Work::read(game);
        work.prioritize(works::primary(&model.settings.metadata_provider));
        let records = [work.record.clone(), work.secondary.clone()];
        let linked = work.record.is_some();
        let vn = work.vn.as_deref();
        let rid = work.pinned.clone().or_else(|| {
            catalog.and_then(|db| works::sole_release(&db.compatibility, &db.presets, vn?))
        });
        let entry = catalog.and_then(|db| {
            db.compatibility
                .entry(vn?, rid.as_deref()?, plugin?, "web", "wasm32", "browser")
        });
        let preset = catalog.and_then(|db| db.presets.preset(vn?, rid.as_deref()?, plugin?));
        let compat = entry.map(|e| e.status.as_str()).unwrap_or_default();
        let pinned = work
            .releases
            .iter()
            .find(|r| Some(&r.release_id) == work.pinned.as_ref());
        let version = pinned.and_then(|r| r.title.clone()).unwrap_or_default();
        let local = string(game, "cover");
        if local.is_empty() {
            let urls = work.posters(sensitive);
            if !urls.is_empty() {
                posters.insert(id.clone(), urls);
            }
        }
        let pinned_ref = pinned.map(|r| (r.release_id.as_str(), version.as_str()));
        let mut record = GameRecord::scanned(
            id.clone(),
            folder.clone(),
            string(game, "relative"),
            game["added"].as_i64().unwrap_or_default(),
        );
        record.family_id = selected
            .map(|c| c.family_id.clone())
            .or_else(|| game["family"].as_str().map(str::to_owned));
        let title = library::title(&record, &records, locale);
        record.title = title.clone();
        let ready = selected.is_some();
        engines.add(&record, &hits);
        let engine = library::engine_name(&record, &hits);
        let emulator_package = installed
            .iter()
            .find(|r| {
                r.runtime
                    .implementations
                    .iter()
                    .any(|i| Some(i.plugin_id.as_str()) == plugin)
            });
        let emulator = emulator_package.map(|r| {
            format!(
                "{} · {}",
                core_title(&r.plugin_id, &r.runtime.display_name),
                core_card_version(&r.version, r.identity.as_ref())
            )
        });
        let history: persistence::History =
            serde_json::from_value(game.clone()).map_err(|e| e.to_string())?;
        let stats = history.stats();
        let view = library::GameView {
            game: &record,
            hits: &hits,
            stats: &stats,
            now_ms: v["now"].as_i64().unwrap_or_default(),
        };
        if library.selected_id == id {
            let choices = candidates
                .iter()
                .map(|c| ChoiceViewModel {
                    id: c.plugin_id.clone(),
                    label: c.plugin_id.clone(),
                })
                .collect::<Vec<_>>();
            model.selection = view.selection(
                library::SelectionInfo {
                    record: work.record.as_ref(),
                    vn,
                    linked,
                    plugin,
                    emulator: emulator.clone().unwrap_or_default(),
                    choices: choices.clone(),
                    bound: ready,
                    missing_core: !ready && !hits.is_empty(),
                    can_open: !v["scan"].is_object(),
                    history: &history.history,
                    steam_app_id: None,
                    releases: &work.releases,
                    pinned: pinned_ref,
                },
                &local_time,
            );
            model.selection.game.folder_name = folder.clone();
            model.selection.other_versions = library::other_versions(&versions, &id);
            model.game_settings = game_view(
                &record,
                game,
                &choices,
                plugin,
                &v["specs"],
                &installed,
                canvas,
                &opts["defaults"],
            )?;
            if let Some(preset) = preset {
                model.game_settings.recommended_available = preset.patch.is_none()
                    && configuration_patch(
                        game,
                        &v["specs"][emulator_package.map(|r| r.plugin_id.as_str()).unwrap_or_default()],
                        &preset.configuration,
                    ).is_ok();
                model.game_settings.recommended_summary = preset.summary.clone();
            }
            let selected = &mut model.selection;
            let pending = &v["pending"][&id];
            selected.matches = work
                .matches
                .iter()
                .map(|m| works::candidate(&works::candidate_id(m), m, locale))
                .collect();
            selected.metadata_busy = pending["busy"] == true;
            selected.releases_busy = selected.metadata_busy && pending["op"] == "releases";
            selected.metadata_error = pending["error"] == true;
            if let Some(text) = pending["text"].as_str() {
                selected.metadata_status = text.into()
            }
            if pending["op"] == "releases" && selected.metadata_error {
                selected.release_error = selected.metadata_status.clone()
            }
            use works::CompatibilityMatch::*;
            let matched = match (vn, rid.as_ref(), plugin, entry) {
                (_, _, _, Some(entry)) => Found(entry),
                (None, ..) => NotLinked,
                (_, None, ..) => ReleaseUndecided,
                (_, Some(id), None, _) => NoEmulator {
                    release_id: id.clone(),
                },
                (_, Some(id), _, _) => NoRecord {
                    release_id: id.clone(),
                },
            };
            selected.compat = works::compat_view(
                matched,
                plugin.unwrap_or_default().into(),
                String::new(),
                v["now"].as_i64().unwrap_or_default(),
            );
        }
        let related_ids = vn.into_iter().collect::<Vec<_>>();
        let ctx = GameSearchContext {
            game: &record,
            title: &title,
            folder_name: &folder,
            detections: &hits,
            engine_label: &engine,
            emulator: plugin,
            emulator_label: emulator.as_deref().unwrap_or_default(),
            candidate_labels: &[],
            records: &records,
            linked: &related_ids,
            pinned: pinned_ref,
        };
        let is_patch = state["game"] == id;
        let show = patches::listed(&ctx, &patch_terms, &patch.link_filter, vn.is_some());
        if show || is_patch {
            let item = PatchGameViewModel {
                id: id.clone(),
                title: title.clone(),
                subtitle: library::subtitle(&record, &hits, emulator.clone()),
                cover_uri: local.clone(),
                linked: vn.is_some(),
            };
            if is_patch {
                patch.game = item.clone();
                if let Some(vn) = vn {
                    let available = match plugin {
                        Some(id) => vec![id],
                        None => candidates.iter().map(|c| c.plugin_id.as_str()).collect(),
                    };
                    let catalog = catalog.and_then(|db| db.patches.as_ref());
                    if let Some(index) = catalog {
                        patch.recipes = patches::recipes(
                            index,
                            vn,
                            &available,
                            preset.and_then(|p| p.patch.as_deref()),
                        )
                    }
                    patch.hint = patches::hint(catalog, vn, &available, patch.recipes.is_empty());
                } else {
                    patch.hint = tr!("先在 游戏设置→作品资料 关联 VNDB 作品").into()
                }
            }
            if show {
                patch.games.push(item)
            }
        }
        if !matches_game_query(&ctx, &terms) {
            continue;
        }
        rows.extend(
            view.card(
                &filters,
                linked,
                ready,
                GameCardViewModel {
                    subtitle: library::subtitle(&record, &hits, emulator),
                    cover_uri: local,
                    compat: compat.into(),
                    version: versions
                        .get(&id)
                        .map(|(_, label)| label.clone())
                        .unwrap_or_default(),
                    ..Default::default()
                },
            ),
        );
    }
    patch.total_games = library.total_count;
    patches::sort(&mut patch.games);
    library.games = nav.cards(rows);
    library.engine_choices = engines.choices(nav);
    let cores = &mut model.cores;
    cores.online_downloads = true;
    cores.local_install = true;
    cores.engines = cores::core_engine_choices();
    let default = string(v, "defaults");
    if !default.is_empty() {
        let package = installed.iter().find(|r| {
            r.runtime
                .implementations
                .iter()
                .any(|i| i.plugin_id == default)
        });
        let settings = &opts["defaults"][&default];
        let work = persistence::work_settings(settings)?;
        cores.default_plugin = default.clone();
        cores.default_fields = fields_for(
            package.map(|r| &v["specs"][&r.plugin_id]),
            &settings["settings"],
            &Value::Null,
        );
        cores.default_configuration_state = if package.is_some() {
            "ready"
        } else {
            "missing-core"
        }
        .into();
        cores.default_render = render::render_view(Some(canvas), work.render.as_ref(), None, false)
    }
    let incoming = &v["replacement"];
    if let Some(plugin) = incoming["id"].as_str()
        && let Some(current) = installed.iter().find(|i| i.plugin_id == plugin)
    {
        let sources = v["sources"].as_array().ok_or("invalid sources")?;
        let source = |id: &Value| {
            sources
                .iter()
                .find(|s| &s["id"] == id)
                .unwrap_or(&Value::Null)
        };
        let old = source(&v["origins"][plugin]);
        let new = source(&incoming["origin"]);
        cores.pending_replacement = CoreReplacementViewModel {
            package_id: plugin.into(),
            display_name: core_title(plugin, &current.runtime.display_name),
            current_origin: string(old, "name"),
            current_origin_url: string(old, "url"),
            current_version: current.version.clone(),
            incoming_origin: string(new, "name"),
            incoming_origin_url: string(new, "url"),
            incoming_version: string(incoming, "version"),
            note: String::new(),
        }
    }
    for s in v["sources"].as_array().ok_or("invalid sources")? {
        let id = string(s, "id");
        let official = s["official"] == true;
        let enabled = s["enabled"] == true;
        let available: Vec<_> = s["entries"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(release)
            .collect();
        cores.sources.push(CoreSourceViewModel {
            id: id.clone(),
            url: string(s, "url"),
            name: string(s, "name"),
            official,
            enabled,
            status: string(s, "status"),
            error: string(s, "error"),
            core_count: available.len() as i32,
            ..Default::default()
        });
        let ids = available
            .iter()
            .chain(
                installed
                    .iter()
                    .filter(|r| v["origins"][&r.plugin_id] == id),
            )
            .map(|r| r.plugin_id.as_str())
            .collect::<std::collections::BTreeSet<_>>();
        for plugin in ids {
            let current = installed.iter().find(|r| r.plugin_id == plugin);
            let active = current.filter(|_| v["origins"][plugin] == id);
            let next = available.iter().find(|r| enabled && r.plugin_id == plugin);
            let Some(row) = active.or(next) else { continue };
            let update = next.filter(|n| {
                active.is_some() && cores::newer_release(n, &row.version, row.identity.as_ref())
            });
            cores.updates_available += i32::from(update.is_some());
            let download = CoreDownloadViewModel {
                phase: if s["loading"] == plugin {
                    "downloading".into()
                } else {
                    String::new()
                },
                ..Default::default()
            };
            let mut card = cores::release_card(
                row,
                active.is_some(),
                active.is_none() && current.is_some(),
                download,
            );
            if let Some(name) = s["titles"][plugin].as_str() {
                name.clone_into(&mut card.name);
            }
            card.stem = row.plugin_id.clone();
            card.message = string(&v["diagnostics"], plugin);
            card.origin_id = id.clone();
            card.origin_label = string(s, "name");
            card.origin_kind = if official { "official" } else { "third-party" }.into();
            card.removable = active.is_some();
            card.update_version = update
                .map(|n| core_card_version(&n.version, n.identity.as_ref()))
                .unwrap_or_default();
            cores.items.push(card);
        }
    }

    cores::sort_cards(&mut cores.items);
    Ok(posters)
}

pub fn fields_for(
    spec: Option<&Value>,
    settings: &Value,
    defaults: &Value,
) -> Vec<ConfigFieldViewModel> {
    spec.and_then(|s| s["settings"].as_array())
        .into_iter()
        .flatten()
        .filter(|f| f["type"] == "bool")
        .map(|field| {
            let key = string(field, "id");
            let value = settings[&key]
                .as_bool()
                .or(defaults[&key].as_bool())
                .or(field["default"].as_bool())
                .unwrap_or(false)
                .to_string();
            ConfigFieldViewModel {
                label: string(field, "label"),
                overridden: settings.get(&key).is_some(),
                kind: "bool".into(),
                key,
                value,
                ..Default::default()
            }
        })
        .collect()
}
pub fn configure_launch(game: &Value, launch: &mut Value, default: &Value) -> Result<(), String> {
    let mut values = persistence::settings(default);
    if let (Some(target), Some(overrides)) =
        (values.as_object_mut(), launch["settings"].as_object())
    {
        target.extend(overrides.clone());
    }
    let work = persistence::work_settings(game)?;
    let extent = render::effective(work.render, || {
        Ok(persistence::work_settings(default)?.render)
    })?;
    launch["settings"] = values;
    launch["render"] = serde_json::json!(extent);
    Ok(())
}
impl Catalog {
    pub fn recommend(
        &self,
        game: &Value,
        plugin: &str,
        spec: &Value,
        global: &shinki_emu_manager_core::InputMapping,
    ) -> Result<Value, String> {
        let work = works::Work::read(game);
        let vn = work.vn.as_deref().ok_or("SHINKI_EMU_METADATA_NOT_LINKED")?;
        let release = work
            .pinned
            .or_else(|| works::sole_release(&self.compatibility, &self.presets, vn))
            .ok_or("SHINKI_EMU_METADATA_NOT_FOUND")?;
        let preset = self
            .presets
            .preset(vn, &release, plugin)
            .ok_or("SHINKI_EMU_METADATA_NOT_FOUND")?;
        if preset.patch.is_some() {
            return Err("SHINKI_EMU_PATCH_REQUIRED".into());
        }
        let mut patch = configuration_patch(game, spec, &preset.configuration)?;
        if let Some(touch) = &preset.touch {
            let mut work = persistence::work_settings(game)?;
            persistence::apply_touch_layout(
                work.input_mapping.get_or_insert_with(|| global.clone()),
                touch,
            )?;
            patch["work"] = serde_json::json!(work);
        }
        Ok(patch)
    }
}

pub fn configuration_patch(
    game: &Value,
    spec: &Value,
    configuration: &std::collections::BTreeMap<String, String>,
) -> Result<Value, String> {
    let mut values = persistence::settings(game);
    let fields = fields_for(Some(spec), &values, &Value::Null);
    let mut patch = serde_json::json!({});
    for (key, value) in configuration {
        let rule = &spec["profile"][key];
        if rule["file"] == "font" {
            persistence::validate_save_path(value)?;
            patch["patchFont"] = Value::String(value.clone());
            continue;
        }
        let (target, flag) = if let Some(setting) = rule["setting"].as_str() {
            (setting, rule["values"][value].as_bool())
        } else {
            (key.as_str(), value.parse::<bool>().ok())
        };
        if !fields
            .iter()
            .any(|field| field.key == target && field.kind == "bool")
        {
            return Err("SHINKI_EMU_CONFIG_FIELD_UNKNOWN".into());
        }
        values[target] = Value::Bool(flag.ok_or("SHINKI_EMU_CONFIG_FIELD_UNKNOWN")?);
    }
    patch["settings"] = values;
    Ok(patch)
}

pub fn patch_state(state: &Value) -> PatchStateViewModel {
    let mut view = PatchStateViewModel {
        script: string(state, "script"),
        patch_directory: string(state, "patch"),
        output_directory: string(state, "output"),
        in_place: state["inPlace"] == true,
        has_backup: state["backup"] == true,
        running: state["running"] == true,
        phase: string(state, "phase"),
        error: string(state, "error"),
        completed: state["completed"].as_u64().unwrap_or_default(),
        total: state["total"].as_u64(),
        step: state["step"].as_i64().unwrap_or_default() as i32,
        output: string(state, "result"),
        rolled_back: state["rolledBack"] == true,
        ..Default::default()
    };
    view.can_start = !view.running
        && state["mismatch"] != true
        && patches::validate_selection(
            !view.script.is_empty(),
            view.in_place,
            !view.output_directory.is_empty(),
        )
        .is_ok();
    view
}

#[cfg(test)]
mod configuration_tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn touch_recommendation_replaces_layout_and_preserves_other_input_settings() {
        let mut mapping = shinki_emu_manager_core::InputMapping::default();
        mapping.gamepad_enabled = false;
        mapping.portrait_overlay = Some(Vec::new());
        let gamepad = mapping.gamepad.clone();
        let touch = serde_json::from_value(json!({
            "landscape": [
                {"command": "gesture.menu", "x": 0.1, "y": 0.9, "size": 48, "opacity": 0.8}
            ]
        })).unwrap();
        persistence::apply_touch_layout(&mut mapping, &touch).unwrap();
        assert_eq!(mapping.overlay[0].command, "gesture.menu");
        assert!(mapping.portrait_overlay.is_none());
        assert!(!mapping.gamepad_enabled);
        assert_eq!(mapping.gamepad, gamepad);
    }

    #[test]
    fn receipt_uses_package_declared_inputs_only() {
        let spec = json!({"settings":[{"id":"option","type":"bool"}],
            "profile":{"choice":{"setting":"option","values":{"a":true}},"face":{"file":"font"}}});
        let mut config = std::collections::BTreeMap::from([
            ("choice".to_string(), "a".into()),
            ("face".to_string(), "dir/font.ttf".into()),
        ]);
        let result = configuration_patch(&Value::Null, &spec, &config).unwrap();
        assert_eq!(
            result,
            json!({"settings":{"option":true},"patchFont":"dir/font.ttf"})
        );
        config.insert("face".into(), "../user.ttf".into());
        assert!(configuration_patch(&Value::Null, &spec, &config).is_err());
        config.remove("face");
        config.insert("choice".into(), "unknown".into());
        assert!(configuration_patch(&Value::Null, &spec, &config).is_err());
    }
}
