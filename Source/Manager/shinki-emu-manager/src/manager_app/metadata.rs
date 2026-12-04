use super::*;
use shinki_emu_manager_ui_slint::tr;

impl ShinkiEmuManagerController {
    pub(super) fn next_metadata_id(&mut self, prefix: &str) -> Result<String, String> {
        self.metadata_sequence = self
            .metadata_sequence
            .checked_add(1)
            .ok_or_else(|| "SHINKI_EMU_METADATA_REQUEST_OVERFLOW".to_owned())?;
        Ok(format!("metadata-{prefix}-{}", self.metadata_sequence))
    }

    /// Resolve the active primary metadata provider. In `"auto"` mode, Chinese
    /// UI users default to NextMoe while non-Chinese users default to VNDB.
    pub(super) fn effective_primary_metadata_provider(&self) -> MetadataProviderId {
        match self.primary_metadata_provider.as_str() {
            "nextmoe" => MetadataProviderId::Nextmoe,
            "vndb" => MetadataProviderId::Vndb,
            _ => match shinki_emu_manager_ui_slint::i18n::current() {
                shinki_emu_manager_ui_slint::i18n::Locale::ZhCn => MetadataProviderId::Nextmoe,
                shinki_emu_manager_ui_slint::i18n::Locale::En
                | shinki_emu_manager_ui_slint::i18n::Locale::Ja => MetadataProviderId::Vndb,
            },
        }
    }

    pub(super) fn bangumi_token(&mut self) -> Result<Option<String>, String> {
        if !self.metadata_tokens_loaded {
            match ManagerSecretStore::open()
                .map_err(|error| error.to_string())?
                .resolve(BANGUMI_SECRET_REFERENCE)
            {
                Ok(token) => {
                    self.metadata_tokens
                        .insert(MetadataProviderId::Bangumi.as_str().into(), token);
                }
                Err(shinki_emu_translation::TranslationError::SecretUnavailable) => {}
                Err(error) => return Err(error.to_string()),
            }
            self.metadata_tokens_loaded = true;
        }
        Ok(self
            .metadata_tokens
            .get(MetadataProviderId::Bangumi.as_str())
            .cloned())
    }

    /// Submit a request for one game and return its request id. A manual
    /// request takes the game out of the automatic linking queue.
    pub(super) fn queue_metadata(
        &mut self,
        game: &GameRecord,
        provider: MetadataProviderId,
        kind: MetadataCommandKind,
        prefix: &str,
    ) -> Result<String, String> {
        if self
            .pending_metadata
            .values()
            .any(|pending| pending.game_id.as_deref() == Some(game.game_id.as_str()))
        {
            return Err("SHINKI_EMU_METADATA_REQUEST_PENDING".into());
        }
        if let MetadataCommandKind::Search(query) = &kind {
            query.validate().map_err(|error| error.to_string())?;
        }
        let request_id = self.next_metadata_id(prefix)?;
        let fetching_releases = matches!(&kind, MetadataCommandKind::FetchReleases(_));
        let access_token = if matches!(&kind, MetadataCommandKind::SyncBangumi(_)) {
            self.bangumi_token()?
        } else {
            None
        };
        self.metadata.submit(MetadataCommand {
            request_id: request_id.clone(),
            case_identity: game.game_id.clone(),
            provider,
            access_token,
            allow_sensitive_cover: self.sensitive_covers,
            kind,
        })?;
        self.pending_metadata.insert(
            request_id.clone(),
            PendingMetadata {
                game_id: Some(game.game_id.clone()),
                fetching_releases,
            },
        );
        self.metadata_status.remove(&game.game_id);
        if prefix != metadata_auto_link::AUTO_LINK_PREFIX {
            self.auto_link_queue.retain(|id| *id != game.game_id);
        }
        Ok(request_id)
    }

    pub(super) fn poll_metadata(&mut self) -> Result<bool, String> {
        let mut changed = false;
        while let Some(completion) = self.metadata.try_recv()? {
            changed = true;
            let pending = self
                .pending_metadata
                .remove(&completion.request_id)
                .ok_or_else(|| "SHINKI_EMU_METADATA_RESPONSE_UNKNOWN".to_owned())?;
            if completion.case_identity != pending.game_id.as_deref().unwrap_or_default() {
                return Err("SHINKI_EMU_METADATA_RESPONSE_IDENTITY_MISMATCH".into());
            }
            let PendingMetadata { game_id, fetching_releases } = pending;
            if self.metadata_sync.request.as_deref() == Some(completion.request_id.as_str()) {
                self.metadata_sync.request = None;
                let result = completion.result.and_then(|payload| match payload {
                    MetadataPayload::Synced(outcome) => self.apply_sync_outcome(*outcome),
                    _ => Err("SHINKI_EMU_METADATA_RESPONSE_UNEXPECTED".into()),
                });
                if let Err(error) = result {
                    self.record_sync_error(error);
                }
                continue;
            }
            if let Some(request) = self
                .auto_link
                .take_if(|request| request.request_id == completion.request_id)
            {
                self.finish_auto_link(request, completion.result)?;
                continue;
            }
            let result = completion.result.and_then(|payload| {
                self.apply_metadata_payload(game_id.as_deref(), completion.provider, payload)
            });
            if let Err(error) = result {
                if let Some(game_id) = game_id {
                    let message = tr!("请求失败，请检查错误信息后重试").into();
                    let status = if fetching_releases {
                        MetadataStatus::ReleaseError(message)
                    } else {
                        MetadataStatus::Error(message)
                    };
                    self.metadata_status.insert(game_id, status);
                }
                self.diagnostic = error;
                self.diagnostic_severity = "error";
            }
        }
        Ok(changed)
    }

    pub(super) fn apply_metadata_payload(
        &mut self,
        game_id: Option<&str>,
        provider: MetadataProviderId,
        payload: MetadataPayload,
    ) -> Result<(), String> {
        match payload {
            MetadataPayload::Search(records) => {
                let game_id =
                    game_id.ok_or_else(|| "SHINKI_EMU_METADATA_REQUEST_UNKNOWN".to_owned())?;
                self.metadata_status.insert(
                    game_id.into(),
                    MetadataStatus::Message(if records.is_empty() {
                        tr!("没有找到作品，请尝试原名、译名或其他关键词").into()
                    } else {
                        tr!("找到 {count} 个作品，请选择关联", count = records.len())
                    }),
                );
                self.store_match_candidates(game_id, provider, records);
                self.diagnostic.clear();
            }
            MetadataPayload::Fetch(work) => {
                let game_id =
                    game_id.ok_or_else(|| "SHINKI_EMU_METADATA_REQUEST_UNKNOWN".to_owned())?;
                let linked_title = self.link_work(game_id, *work)?;
                self.metadata_status
                    .insert(game_id.into(), MetadataStatus::Message(tr!("已关联：{title}", title = linked_title)));
                self.diagnostic.clear();
            }
            MetadataPayload::Releases(mut releases) => {
                let game_id =
                    game_id.ok_or_else(|| "SHINKI_EMU_METADATA_REQUEST_UNKNOWN".to_owned())?;
                // A refreshed list must not discard the selected release's cached details.
                if let Some(pinned) = self.pinned_releases.get(game_id)
                    && !releases
                        .iter()
                        .any(|release| release.release_id == pinned.release_id)
                    && let Some(previous) = self.releases.get_mut(game_id)
                    && let Some(index) = previous
                        .iter()
                        .position(|release| release.release_id == pinned.release_id)
                {
                    releases.push(previous.swap_remove(index));
                }
                self.releases.insert(game_id.into(), releases);
            }
            MetadataPayload::BangumiPlaySynced => self.diagnostic.clear(),
            MetadataPayload::Synced(_) => {
                return Err("SHINKI_EMU_METADATA_RESPONSE_UNEXPECTED".into());
            }
        }
        Ok(())
    }

    pub(super) fn store_match_candidates(
        &mut self,
        game_id: &str,
        provider: MetadataProviderId,
        records: Vec<MetadataRecord>,
    ) {
        for (index, record) in records.into_iter().enumerate() {
            let candidate_id = format!(
                "match-{}-{index}",
                sha256_id(&format!(
                    "{game_id}:{}:{}",
                    provider.as_str(),
                    record.remote_id
                ))
            );
            self.match_candidates
                .insert(candidate_id, (game_id.to_owned(), record));
        }
    }

    pub(super) fn link_work(&mut self, game_id: &str, work: WorkMetadata) -> Result<String, String> {
        use shinki_emu_manager_core::{ExternalIdentityRecord, MetadataSnapshotRecord, MetadataSnapshotState};
        if work.vndb.provider != MetadataProviderId::Vndb
            || !shinki_emu_metadata::is_vndb_vn_id(&work.vndb.remote_id)
            || work.nextmoe.as_ref().is_some_and(|record| record.provider != MetadataProviderId::Nextmoe)
        {
            return Err("SHINKI_EMU_METADATA_RESPONSE_IDENTITY_MISMATCH".into());
        }
        let title = if self.effective_primary_metadata_provider() == MetadataProviderId::Nextmoe {
            work.nextmoe.as_ref().unwrap_or(&work.vndb)
        } else {
            &work.vndb
        }.title.clone();
        let now = unix_time_ms()?;
        let identity = |provider: MetadataProviderId, remote_id: String| ExternalIdentityRecord {
            game_id: game_id.into(),
            provider: provider.as_str().into(),
            remote_id,
            provenance: if provider == MetadataProviderId::Vndb { "metadata-provider" } else { "vndb-reference" }.into(),
            linked_at_unix_ms: now,
        };
        let mut records = Vec::new();
        for record in std::iter::once(&work.vndb).chain(work.nextmoe.as_ref()) {
            let row = identity(record.provider, record.remote_id.clone());
            let snapshot = MetadataSnapshotRecord {
                game_id: game_id.into(),
                provider: row.provider.clone(),
                remote_id: row.remote_id.clone(),
                metadata_json: serde_json::to_string(record)
                    .map_err(|_| "SHINKI_EMU_METADATA_SERIALIZATION")?,
                fetched_at_unix_ms: now,
                state: MetadataSnapshotState::Fresh,
            };
            records.push((row, Some(snapshot)));
        }
        if let Some(subject_id) = work.bangumi_subject_id.filter(|id| *id > 0) {
            records.push((identity(MetadataProviderId::Bangumi, subject_id.to_string()), None));
        }

        let previous = self.library.external_identities(game_id).map_err(|error| error.to_string())?;
        let old_vndb = Self::vndb_id(&previous);
        let different_work = old_vndb.is_some_and(|id| id != work.vndb.remote_id);
        if !different_work && previous.iter().any(|old| {
            let incoming = records.iter().find(|(new, _)| new.provider == old.provider);
            match incoming {
                Some((new, _)) => new.remote_id != old.remote_id,
                None => old_vndb.is_none(),
            }
        }) {
            return Err("SHINKI_EMU_METADATA_ASSOCIATION_CONFLICT".into());
        }
        let reset_release = different_work || previous.is_empty();
        self.library.save_work_association(game_id, &records, different_work, reset_release)
            .map_err(|error| error.to_string())?;
        if reset_release {
            self.pinned_releases.remove(game_id);
            self.releases.remove(game_id);
        }
        let cover_result = match &work.cover {
            Some(cover) => store_cover(&self.data_dir, game_id, cover),
            None if reset_release => remove_work_cover(&self.data_dir, game_id),
            None => Ok(()),
        };
        if let Err(error) = cover_result {
            tracing::warn!(event = "shinki.emu.metadata.cover_update_failed", diagnostic_code = %error);
        }
        self.match_candidates.retain(|_, (id, _)| id != game_id);
        Ok(title)
    }

    /// Insert a provider record in tests covering provider selection and cached metadata.
    #[cfg(test)]
    pub(super) fn link_metadata(
        &mut self,
        game_id: &str,
        provider: MetadataProviderId,
        record: MetadataRecord,
        cover: Option<CoverAsset>,
    ) -> Result<String, String> {
        let linked_title = record.title.clone();
        if let Some(cover) = cover.as_ref() {
            store_cover(&self.data_dir, game_id, cover)?;
        }
        let encoded = serde_json::to_string(&record)
            .map_err(|_| "SHINKI_EMU_METADATA_SERIALIZATION".to_owned())?;
        let now = unix_time_ms()?;
        self.library
            .set_external_identity(&shinki_emu_manager_core::ExternalIdentityRecord {
                game_id: game_id.into(),
                provider: provider.as_str().into(),
                remote_id: record.remote_id.clone(),
                provenance: "metadata-provider".into(),
                linked_at_unix_ms: now,
            })
            .map_err(|error| error.to_string())?;
        self.library
            .set_metadata_snapshot(&shinki_emu_manager_core::MetadataSnapshotRecord {
                game_id: game_id.into(),
                provider: provider.as_str().into(),
                remote_id: record.remote_id,
                metadata_json: encoded,
                fetched_at_unix_ms: now,
                state: shinki_emu_manager_core::MetadataSnapshotState::Fresh,
            })
            .map_err(|error| error.to_string())?;
        self.match_candidates.retain(|_, (id, _)| id != game_id);
        Ok(linked_title)
    }

    #[cfg(test)]
    pub(super) fn metadata_record(
        &self,
        game_id: &str,
        provider: MetadataProviderId,
    ) -> Result<Option<MetadataRecord>, String> {
        let identities = self
            .library
            .external_identities(game_id)
            .map_err(|error| error.to_string())?;
        let Some(identity) = identities
            .iter()
            .find(|identity| identity.provider == provider.as_str())
        else {
            return Ok(None);
        };
        let snapshot = self
            .library
            .metadata_snapshot(game_id, provider.as_str())
            .map_err(|error| error.to_string())?;
        Self::decode_metadata_snapshot(identity, snapshot.as_ref())
    }

    pub(super) fn metadata_from_snapshot(
        game_id: &str,
        identities: &[shinki_emu_manager_core::ExternalIdentityRecord],
        snapshots: &BTreeMap<(String, String), shinki_emu_manager_core::MetadataSnapshotRecord>,
        primary: MetadataProviderId,
    ) -> Result<[Option<MetadataRecord>; 3], String> {
        let secondary = match primary {
            MetadataProviderId::Nextmoe => MetadataProviderId::Vndb,
            _ => MetadataProviderId::Nextmoe,
        };
        let mut records = [None, None, None];
        for (slot, provider) in records
            .iter_mut()
            .zip([primary, secondary, MetadataProviderId::Bangumi])
        {
            let Some(identity) = identities
                .iter()
                .find(|entry| entry.provider == provider.as_str())
            else {
                continue;
            };
            let snapshot = snapshots.get(&(game_id.to_owned(), provider.as_str().to_owned()));
            *slot = Self::decode_metadata_snapshot(identity, snapshot)?;
        }
        Ok(records)
    }

    fn decode_metadata_snapshot(
        identity: &shinki_emu_manager_core::ExternalIdentityRecord,
        snapshot: Option<&shinki_emu_manager_core::MetadataSnapshotRecord>,
    ) -> Result<Option<MetadataRecord>, String> {
        snapshot
            .map(|snapshot| {
                if snapshot.remote_id != identity.remote_id {
                    return Err("SHINKI_EMU_METADATA_SNAPSHOT_IDENTITY_MISMATCH".into());
                }
                let mut record: MetadataRecord = serde_json::from_str(&snapshot.metadata_json)
                    .map_err(|_| "SHINKI_EMU_METADATA_SNAPSHOT_INVALID".to_owned())?;
                // Snapshots fetched before VNDB formatting was converted still
                // carry raw BBCode; conversion is idempotent for newer ones.
                if record.provider == MetadataProviderId::Vndb {
                    record.description = record
                        .description
                        .map(|description| plain_description(&description));
                }
                Ok(record)
            })
            .transpose()
    }
}
