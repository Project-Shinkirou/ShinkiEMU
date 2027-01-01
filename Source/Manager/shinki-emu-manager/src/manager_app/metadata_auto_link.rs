//! Match completed Steam installations by store ID without sending local paths.
use super::*;
use shinki_emu_manager_domain::works::valid_auto_link_candidate;
use shinki_emu_manager_ui_slint::{describe_error, tr};

pub(super) const AUTO_LINK_ATTEMPTED_KEY: &str = "metadata.auto_link_attempted";
pub(super) const AUTO_LINK_PREFIX: &str = "auto";

pub(super) struct AutoLinkRequest {
    pub(super) request_id: String,
    pub(super) game_id: String,
    app_id: u32,
    // A successful release lookup is followed by fetching the work itself.
    selected: Option<(String, GameRelease)>,
}

fn unique_steam_release(app_id: u32, results: &[MetadataRelease]) -> Option<(String, GameRelease)> {
    let [r] = results else { return None };
    let [vn] = r.vn_ids.as_slice() else {
        return None;
    };
    if r.patch != Some(false)
        || r.official != Some(true)
        || !r.steam_app_ids.contains(&app_id)
        || !shinki_emu_metadata::is_vndb_vn_id(vn)
    {
        return None;
    }
    Some((
        vn.clone(),
        GameRelease {
            release_id: r.release_id.clone(),
            title: r.title.clone().unwrap_or_default(),
        },
    ))
}

impl ShinkiEmuManagerController {
    pub(super) fn enqueue_steam_links(&mut self, updates: Vec<(String, Option<u32>)>) {
        for (id, app) in updates {
            let Some(app) = app else {
                self.steam_app_ids.remove(&id);
                continue;
            };
            self.steam_app_ids.insert(id.clone(), app);
            if !self.auto_link_attempted.contains(&id)
                && !self.pinned_releases.contains_key(&id)
                && !self.auto_link_queue.contains(&id)
                && self
                    .auto_link
                    .as_ref()
                    .is_none_or(|active| active.game_id != id)
            {
                self.auto_link_queue.push_back(id);
            }
        }
        if let Err(error) = self.pump_auto_link() {
            tracing::warn!(event="shinki.emu.metadata.steam_link_failed", %error);
        }
    }
    fn pump_auto_link(&mut self) -> Result<(), String> {
        if self.auto_link.is_some() {
            return Ok(());
        }
        while let Some(game_id) = self.auto_link_queue.pop_front() {
            let Some(&app_id) = self.steam_app_ids.get(&game_id) else {
                continue;
            };
            if self.auto_link_attempted.contains(&game_id)
                || self.pinned_releases.contains_key(&game_id)
                || self
                    .pending_metadata
                    .values()
                    .any(|p| p.game_id.as_deref() == Some(game_id.as_str()))
            {
                continue;
            }
            let Some(game) = self.library.game(&game_id).map_err(|e| e.to_string())? else {
                continue;
            };
            match self.queue_metadata(
                &game,
                MetadataProviderId::Vndb,
                MetadataCommandKind::SteamReleases(app_id),
                AUTO_LINK_PREFIX,
            ) {
                Ok(request_id) => {
                    self.metadata_status.insert(
                        game_id.clone(),
                        MetadataStatus::Message(tr!("正在 VNDB 自动匹配…").into()),
                    );
                    self.auto_link = Some(AutoLinkRequest {
                        game_id,
                        app_id,
                        request_id,
                        selected: None,
                    });
                }
                Err(error) => self.stop_auto_link(game_id, error),
            }
            break;
        }
        Ok(())
    }
    pub(super) fn finish_auto_link(
        &mut self,
        request: AutoLinkRequest,
        result: Result<MetadataPayload, String>,
    ) -> Result<(), String> {
        let AutoLinkRequest {
            game_id,
            app_id,
            selected,
            ..
        } = request;
        self.metadata_status.remove(&game_id);
        if self.steam_app_ids.get(&game_id) != Some(&app_id)
            || self.pinned_releases.contains_key(&game_id)
            || self.auto_link_attempted.contains(&game_id)
            || self
                .library
                .game(&game_id)
                .map_err(|e| e.to_string())?
                .is_none()
        {
            return self.pump_auto_link();
        }
        let identities = self
            .library
            .external_identities(&game_id)
            .map_err(|e| e.to_string())?;
        let vn = Self::vndb_id(&identities);
        let provider = MetadataProviderId::Vndb;
        let release = match (selected, result) {
            (_, Err(error)) => {
                self.stop_auto_link(game_id, error);
                return Ok(());
            }
            (None, Ok(MetadataPayload::Releases(releases))) => {
                let Some((remote_id, release)) = unique_steam_release(app_id, &releases) else {
                    self.mark_auto_link_attempted(&game_id)?;
                    return self.pump_auto_link();
                };
                if identities.is_empty() {
                    let game = self.game(&game_id)?;
                    match self.queue_metadata(
                        &game,
                        provider,
                        MetadataCommandKind::Fetch(remote_id.clone()),
                        AUTO_LINK_PREFIX,
                    ) {
                        Ok(request_id) => {
                            self.metadata_status.insert(
                                game_id.clone(),
                                MetadataStatus::Message(tr!("正在自动关联…").into()),
                            );
                            self.auto_link = Some(AutoLinkRequest {
                                game_id,
                                app_id,
                                request_id,
                                selected: Some((remote_id, release)),
                            });
                        }
                        Err(error) => self.stop_auto_link(game_id, error),
                    }
                    return Ok(());
                }
                // Only supplement an existing manual association if the work agrees.
                if vn != Some(remote_id.as_str()) {
                    self.mark_auto_link_attempted(&game_id)?;
                    return self.pump_auto_link();
                }
                release
            }
            (Some((remote_id, release)), Ok(MetadataPayload::Fetch(work))) => {
                if !identities.is_empty() {
                    return self.pump_auto_link();
                }
                if !valid_auto_link_candidate(provider, &work.vndb)
                    || work.vndb.remote_id != remote_id
                {
                    self.stop_auto_link(
                        game_id,
                        "SHINKI_EMU_METADATA_RESPONSE_IDENTITY_MISMATCH".into(),
                    );
                    return Ok(());
                }
                match self.link_work(&game_id, *work) {
                    Ok(title) => {
                        self.metadata_status.insert(
                            game_id.clone(),
                            MetadataStatus::Message(tr!("已自动关联：{title}", title = title)),
                        );
                    }
                    Err(error) => {
                        self.stop_auto_link(game_id, error);
                        return Ok(());
                    }
                }
                release
            }
            _ => return Err("SHINKI_EMU_METADATA_RESPONSE_UNEXPECTED".into()),
        };
        self.library
            .set_game_release(&game_id, Some(&release))
            .map_err(|e| e.to_string())?;
        self.pinned_releases.insert(game_id.clone(), release);
        self.mark_auto_link_attempted(&game_id)?;
        self.pump_auto_link()
    }
    /// End the batch after a failed request. Keep its error with the affected
    /// game and let the remaining games retry at the next trigger.
    fn stop_auto_link(&mut self, game_id: String, error: String) {
        tracing::warn!(
            event = "shinki.emu.metadata.auto_link_stopped",
            remaining = self.auto_link_queue.len(),
            diagnostic_code = %error
        );
        self.auto_link_queue.clear();
        let reason = describe_error(&error);
        let message = if reason.detail.is_empty() {
            reason.title
        } else {
            reason.detail
        };
        self.metadata_status
            .insert(game_id, MetadataStatus::Error(message));
    }

    pub(super) fn mark_auto_link_attempted(&mut self, game_id: &str) -> Result<(), String> {
        let present = self
            .library
            .list_games()
            .map_err(|error| error.to_string())?
            .into_iter()
            .map(|game| game.game_id)
            .collect::<BTreeSet<_>>();
        self.auto_link_attempted.insert(game_id.to_owned());
        self.auto_link_attempted.retain(|id| present.contains(id));
        self.library
            .set_app_state(AUTO_LINK_ATTEMPTED_KEY, &self.auto_link_attempted)
            .map_err(|error| error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn steam_never_picks_a_bundle_patch_or_ambiguous_release() {
        let mut r = MetadataRelease {
            release_id: "r66916".into(),
            vn_ids: vec!["v4".into()],
            steam_app_ids: vec![324160],
            official: Some(true),
            patch: Some(false),
            ..Default::default()
        };
        let choose = |r: &MetadataRelease| unique_steam_release(324160, std::slice::from_ref(r));
        let (v, release) = choose(&r).unwrap();
        assert_eq!(v, "v4");
        assert_eq!(release.release_id, "r66916");
        assert!(unique_steam_release(42, std::slice::from_ref(&r)).is_none());
        assert!(unique_steam_release(324160, &[r.clone(), r.clone()]).is_none());
        r.patch = Some(true);
        assert!(choose(&r).is_none());
        r.patch = Some(false);
        r.official = None;
        assert!(choose(&r).is_none());
        r.official = Some(true);
        r.vn_ids.push("v4060".into());
        assert!(choose(&r).is_none());
    }
}
