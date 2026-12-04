use super::*;
use metadata_runtime::MetadataCompletion;
use shinki_emu_manager_ui_slint::describe_error;
use std::sync::mpsc;

struct Harness {
    app: ShinkiEmuManagerController,
    commands: mpsc::Receiver<MetadataCommand>,
    completions: mpsc::Sender<MetadataCompletion>,
    _root: tempfile::TempDir,
}

fn harness(_network: bool) -> Harness {
    let root = tempfile::tempdir().unwrap();
    let mut app = ShinkiEmuManagerController::open_library(
        root.path().into(),
        FrameMailbox::new(),
        Vec::new(),
    )
    .unwrap();
    let (runtime, commands, completions) = MetadataRuntime::scripted();
    app.metadata = runtime;
    app.primary_metadata_provider = "vndb".into();
    Harness {
        app,
        commands,
        completions,
        _root: root,
    }
}

impl Harness {
    fn add_game(&mut self, id: &str, title: &str) {
        self.app
            .library
            .add_game(&GameRecord {
                game_id: id.into(),
                title: title.into(),
                user_title: None,
                location: format!("fixtures/{id}"),
                family_id: None,
                content_fingerprint: None,
                added_at_unix_ms: 1,
            })
            .unwrap();
    }

    fn submitted(&self) -> Option<MetadataCommand> {
        self.commands.try_recv().ok()
    }

    fn complete(&mut self, command: MetadataCommand, result: Result<MetadataPayload, String>) {
        self.completions
            .send(MetadataCompletion {
                request_id: command.request_id,
                case_identity: command.case_identity,
                provider: command.provider,
                result,
            })
            .unwrap();
        assert!(self.app.poll_metadata().unwrap());
    }

    fn vndb_remote_id(&self, game_id: &str) -> Option<String> {
        self.app
            .library
            .external_identities(game_id)
            .unwrap()
            .into_iter()
            .find(|identity| identity.provider == "vndb")
            .map(|identity| identity.remote_id)
    }


    fn candidates(&self, game_id: &str) -> usize {
        self.app
            .match_candidates
            .values()
            .filter(|(id, _)| id == game_id)
            .count()
    }
}

fn record(remote_id: &str, title: &str, alternate: &[&str]) -> MetadataRecord {
    MetadataRecord {
        provider: MetadataProviderId::Vndb,
        remote_id: remote_id.into(),
        title: title.into(),
        localized_titles: Vec::new(),
        description: None,
        alternate_titles: alternate.iter().map(|title| (*title).into()).collect(),
        developers: Vec::new(),
        tags: Vec::new(),
        release_date: None,
        platforms: Vec::new(),
        engine: None,
        cover: None,
        sensitive: false,
    }
}

fn search_title(command: &MetadataCommand) -> &str {
    match &command.kind {
        MetadataCommandKind::Search(query) => &query.title,
        other => panic!("expected search, got {other:?}"),
    }
}

#[test]
fn unique_normalized_match_is_fetched_and_linked() {
    let mut h = harness(true);
    h.add_game("first", "サクラノ詩 －櫻の森の上を舞う－");
    h.app.enqueue_auto_link().unwrap();
    let search = h.submitted().unwrap();
    assert_eq!(search.provider, MetadataProviderId::Vndb);
    assert_eq!(search_title(&search), "サクラノ詩 －櫻の森の上を舞う－");
    assert!(h.submitted().is_none());
    h.complete(
        search,
        Ok(MetadataPayload::Search(vec![
            record("v1", "Sakura no Uta", &[]),
            record("v1", "Sakura no Uta", &["サクラノ詩　-櫻の森の上を舞う-"]),
            record("v2", "Sakura no Toki", &["サクラノ刻"]),
        ])),
    );
    let fetch = h.submitted().unwrap();
    assert!(matches!(&fetch.kind, MetadataCommandKind::Fetch(id) if id == "v1"));
    assert!(h.vndb_remote_id("first").is_none());
    assert!(!h.app.auto_link_attempted.contains("first"));
    h.complete(
        fetch,
        Ok(MetadataPayload::fetched(record("v1", "Sakura no Uta", &[]), None)),
    );
    assert_eq!(h.vndb_remote_id("first").as_deref(), Some("v1"));
    let identity = h.app.library.external_identities("first").unwrap();
    assert_eq!(identity[0].provenance, "metadata-provider");
    assert_eq!(h.candidates("first"), 0);
    assert!(h.app.auto_link_attempted.contains("first"));
    assert!(h.app.auto_link.is_none());
}

#[test]
fn sole_non_exact_candidate_is_fetched_and_linked() {
    let mut h = harness(true);
    h.add_game("game", "Localized release");
    h.app.enqueue_auto_link().unwrap();
    let search = h.submitted().unwrap();
    h.complete(
        search,
        Ok(MetadataPayload::Search(vec![record("v10", "Original title", &[])])),
    );
    let fetch = h.submitted().unwrap();
    assert!(matches!(&fetch.kind, MetadataCommandKind::Fetch(id) if id == "v10"));
    assert!(h.vndb_remote_id("game").is_none());
    h.complete(
        fetch,
        Ok(MetadataPayload::fetched(record("v10", "Original title", &[]), None)),
    );
    assert_eq!(h.vndb_remote_id("game").as_deref(), Some("v10"));
    assert!(h.app.auto_link_attempted.contains("game"));
}

#[test]
fn invalid_rows_and_duplicate_ids_do_not_count_as_other_works() {
    let mut h = harness(true);
    h.add_game("game", "Localized release");
    h.app.enqueue_auto_link().unwrap();
    let search = h.submitted().unwrap();
    let mut wrong_provider = record("v13", "Localized release", &[]);
    wrong_provider.provider = MetadataProviderId::Bangumi;
    h.complete(
        search,
        Ok(MetadataPayload::Search(vec![
            record("v10", "Original title", &[]),
            record("v10", "Another translation", &[]),
            record("r11", "Localized release", &[]),
            record("v12", " ", &[""]),
            wrong_provider,
        ])),
    );
    let fetch = h.submitted().unwrap();
    assert!(matches!(&fetch.kind, MetadataCommandKind::Fetch(id) if id == "v10"));
    assert_eq!(h.candidates("game"), 1);
}

#[test]
fn mismatched_fetch_identity_is_not_linked_or_marked_attempted() {
    for wrong_provider in [false, true] {
        let mut h = harness(true);
        h.add_game("game", "Localized release");
        h.app.enqueue_auto_link().unwrap();
        let search = h.submitted().unwrap();
        h.complete(
            search,
            Ok(MetadataPayload::Search(vec![record("v10", "Original title", &[])])),
        );
        let fetch = h.submitted().unwrap();
        let mut result = record(if wrong_provider { "v10" } else { "v11" }, "Original title", &[]);
        if wrong_provider {
            result.provider = MetadataProviderId::Bangumi;
        }
        h.complete(
            fetch,
            Ok(MetadataPayload::fetched(result, None)),
        );
        assert!(h.vndb_remote_id("game").is_none());
        assert!(!h.app.auto_link_attempted.contains("game"));
        assert!(h.app.auto_link.is_none());
    }
}

#[test]
fn a_link_saved_while_fetching_wins_over_the_automatic_candidate() {
    let mut h = harness(true);
    h.add_game("game", "Localized release");
    h.app.enqueue_auto_link().unwrap();
    let search = h.submitted().unwrap();
    h.complete(
        search,
        Ok(MetadataPayload::Search(vec![record("v10", "Original title", &[])])),
    );
    let fetch = h.submitted().unwrap();
    h.app.link_metadata("game", MetadataProviderId::Vndb, record("v20", "Chosen title", &[]), None).unwrap();
    h.complete(
        fetch,
        Ok(MetadataPayload::fetched(record("v10", "Original title", &[]), None)),
    );
    assert_eq!(h.vndb_remote_id("game").as_deref(), Some("v20"));
}

#[test]
fn ambiguous_or_missing_matches_keep_candidates_and_continue_the_batch() {
    let mut h = harness(true);
    h.add_game("a", "Air");
    h.add_game("b", "Kanon");
    h.add_game("c", "Clannad");
    h.app.enqueue_auto_link().unwrap();
    let first = h.submitted().unwrap();
    assert_eq!(search_title(&first), "Air");
    assert!(h.submitted().is_none());
    h.complete(
        first,
        Ok(MetadataPayload::Search(vec![
            record("v1", "AIR", &[]),
            record("v2", "Air (2005)", &["ＡＩＲ"]),
        ])),
    );
    assert!(h.vndb_remote_id("a").is_none());
    assert_eq!(h.candidates("a"), 2);
    let second = h.submitted().unwrap();
    assert_eq!(search_title(&second), "Clannad");
    h.complete(
        second,
        Ok(MetadataPayload::Search(vec![
            record("v3", "Clannad retail", &[]),
            record("v4", "Clannad trial", &[]),
        ])),
    );
    assert!(h.vndb_remote_id("c").is_none());
    assert_eq!(h.candidates("c"), 2);
    let third = h.submitted().unwrap();
    assert_eq!(search_title(&third), "Kanon");
    h.complete(third, Ok(MetadataPayload::Search(Vec::new())));
    assert!(h.vndb_remote_id("b").is_none());
    assert_eq!(h.candidates("b"), 0);
    assert!(h.submitted().is_none());
    assert!(h.app.auto_link_attempted.contains("a"));
    assert!(h.app.auto_link_attempted.contains("b"));
    assert!(h.app.auto_link_attempted.contains("c"));
}

#[test]
fn attempted_games_are_not_searched_again_after_restart() {
    let mut h = harness(true);
    h.add_game("first", "Air");
    h.app.enqueue_auto_link().unwrap();
    let search = h.submitted().unwrap();
    h.complete(search, Ok(MetadataPayload::Search(Vec::new())));
    h.app.enqueue_auto_link().unwrap();
    assert!(h.submitted().is_none());

    let root = h._root.path().to_owned();
    drop(h.app);
    let mut app =
        ShinkiEmuManagerController::open_library(root, FrameMailbox::new(), Vec::new()).unwrap();
    // This is also the key used before adding single-candidate matching.
    assert_eq!(
        app.library
            .app_state::<BTreeSet<String>>("metadata.auto_link_attempted")
            .unwrap(),
        Some(BTreeSet::from(["first".into()]))
    );
    let (runtime, commands, _completions) = MetadataRuntime::scripted();
    app.metadata = runtime;
    assert!(app.auto_link_attempted.contains("first"));
    app.enqueue_auto_link().unwrap();
    assert!(commands.try_recv().is_err());
}

#[test]
fn manually_unlinked_games_are_not_linked_again_after_restart() {
    let mut h = harness(true);
    h.add_game("first", "Air");
    h.app.selected_case_id = Some("first".into());
    h.app
        .apply_metadata_payload(
            Some("first"),
            MetadataProviderId::Vndb,
            MetadataPayload::fetched(record("v1", "AIR", &[]), None),
        )
        .unwrap();
    h.app.unlink_identity().unwrap();
    assert!(h.vndb_remote_id("first").is_none());
    h.app.enqueue_auto_link().unwrap();
    assert!(h.submitted().is_none());

    let root = h._root.path().to_owned();
    drop(h.app);
    let mut app = ShinkiEmuManagerController::open_library(root, FrameMailbox::new(), Vec::new()).unwrap();
    let (runtime, commands, _completions) = MetadataRuntime::scripted();
    app.metadata = runtime;
    app.enqueue_auto_link().unwrap();
    assert!(commands.try_recv().is_err());
}

#[test]
fn two_installed_copies_link_one_work_and_stay_independent() {
    let mut h = harness(true);
    h.add_game("retail", "Air");
    h.add_game("download", "Air");
    h.app.enqueue_auto_link().unwrap();
    let mut linked = Vec::new();
    for _ in 0..2 {
        let search = h.submitted().unwrap();
        linked.push(search.case_identity.clone());
        h.complete(
            search,
            Ok(MetadataPayload::Search(vec![record("v1", "Air", &[])])),
        );
        let fetch = h.submitted().unwrap();
        h.complete(
            fetch,
            Ok(MetadataPayload::fetched(record("v1", "Air", &[]), None)),
        );
    }
    linked.sort();
    assert_eq!(linked, ["download", "retail"]);
    assert!(h.submitted().is_none());
    assert_eq!(h.vndb_remote_id("retail").as_deref(), Some("v1"));
    assert_eq!(h.vndb_remote_id("download").as_deref(), Some("v1"));

    h.app.selected_case_id = Some("retail".into());
    h.app.releases.insert(
        "retail".into(),
        vec![
            MetadataRelease { release_id: "r10".into(), title: Some("初回限定版".into()), released: None, platforms: Vec::new() },
            MetadataRelease { release_id: "r11".into(), title: Some("通常版".into()), released: None, platforms: Vec::new() },
        ],
    );
    h.app.pin_release("r10").unwrap();
    h.app
        .library
        .set_game_settings(
            "retail",
            &shinki_emu_manager_core::GameSettings {
                emulator_id: Some("rfvp".into()),
                ..Default::default()
            },
        )
        .unwrap();
    let play = h.app.library.start_play_session("retail", 1_000).unwrap();
    h.app
        .library
        .end_play_session(
            &play,
            4_000,
            shinki_emu_manager_core::PlaySessionEndReason::Leave,
        )
        .unwrap();

    let model = h.app.model().unwrap();
    let version = |id: &str| {
        model
            .library
            .games
            .iter()
            .find(|card| card.id == id)
            .unwrap()
            .version
            .clone()
    };
    assert_eq!(version("retail"), "初回限定版");
    assert_eq!(version("download"), "download");
    assert_eq!(
        model.selection.other_versions,
        [shinki_emu_manager_ui_slint::ChoiceViewModel {
            id: "download".into(),
            label: "download".into(),
        }]
    );
    assert_eq!(h.app.library.game_release("download").unwrap(), None);
    assert_eq!(h.app.library.game_settings("download").unwrap(), None);
    assert_eq!(h.app.library.play_stats("download").unwrap().session_count, 0);
    assert_eq!(h.app.library.play_stats("retail").unwrap().session_count, 1);

    h.app.unlink_identity().unwrap();
    assert!(h.vndb_remote_id("retail").is_none());
    assert_eq!(h.vndb_remote_id("download").as_deref(), Some("v1"));
    assert!(h
        .app
        .library
        .metadata_snapshot("download", "vndb")
        .unwrap()
        .is_some());
    let model = h.app.model().unwrap();
    assert!(model.library.games.iter().all(|card| card.version.is_empty()));
    assert!(model.selection.other_versions.is_empty());
}

#[test]
fn request_error_stops_the_batch_without_marking() {
    let mut h = harness(true);
    h.add_game("a", "Air");
    h.add_game("b", "Kanon");
    h.app.enqueue_auto_link().unwrap();
    let first = h.submitted().unwrap();
    h.complete(first, Err("SHINKI_EMU_METADATA_RATE_LIMITED".into()));
    assert!(h.submitted().is_none());
    assert!(h.app.auto_link_queue.is_empty());
    assert!(h.app.auto_link_attempted.is_empty());
    let model = h.app.model().unwrap();
    assert!(!model.notices.items.iter().any(|notice| notice.code == "SHINKI_EMU_METADATA_RATE_LIMITED"));
    h.app.selected_case_id = Some("a".into());
    let selection = h.app.model().unwrap().selection;
    assert!(selection.metadata_error);
    assert_eq!(
        selection.metadata_status,
        describe_error("SHINKI_EMU_METADATA_RATE_LIMITED").detail
    );
    h.app.selected_case_id = Some("b".into());
    assert!(!h.app.model().unwrap().selection.metadata_error);
    h.app.selected_case_id = Some("a".into());

    h.app.enqueue_auto_link().unwrap();
    let retried = h.submitted().unwrap();
    assert_eq!(search_title(&retried), "Air");
    assert!(!h.app.model().unwrap().selection.metadata_error);
    assert!(h.app.model().unwrap().selection.metadata_busy);
    h.complete(retried, Err("SHINKI_EMU_METADATA_RATE_LIMITED".into()));
    assert!(h.app.model().unwrap().selection.metadata_error);
    h.app.search_metadata("Air").unwrap();
    let manual = h.submitted().unwrap();
    assert!(!h.app.model().unwrap().selection.metadata_error);
    h.complete(manual, Ok(MetadataPayload::Search(Vec::new())));
    let selection = h.app.model().unwrap().selection;
    assert!(!selection.metadata_error);
    assert!(!selection.metadata_busy);
}

#[test]
fn manual_request_removes_a_waiting_game_from_the_queue() {
    let mut h = harness(true);
    h.add_game("a", "Air");
    h.add_game("b", "Kanon");
    h.app.enqueue_auto_link().unwrap();
    let first = h.submitted().unwrap();
    assert_eq!(h.app.auto_link_queue, ["b"]);
    h.app.selected_case_id = Some("b".into());
    h.app.search_metadata("Kanon").unwrap();
    assert!(h.app.auto_link_queue.is_empty());
    let manual = h.submitted().unwrap();
    h.complete(first, Ok(MetadataPayload::Search(Vec::new())));
    assert!(h.submitted().is_none());
    h.complete(
        manual,
        Ok(MetadataPayload::Search(vec![record("v3", "Kanon", &[])])),
    );
    assert!(h.vndb_remote_id("b").is_none());
    assert!(!h.app.auto_link_attempted.contains("b"));
}

#[test]
fn stored_vndb_descriptions_are_shown_without_formatting() {
    let mut h = harness(false);
    h.add_game("first", "Air");
    let mut linked = record("v1", "AIR", &[]);
    linked.description = Some("[b]Summer[/b] story.\n[spoiler]Secret[/spoiler]".into());
    h.app
        .link_metadata("first", MetadataProviderId::Vndb, linked, None)
        .unwrap();
    let shown = h
        .app
        .metadata_record("first", MetadataProviderId::Vndb)
        .unwrap()
        .unwrap();
    assert_eq!(shown.description.as_deref(), Some("Summer story."));
}

#[test]
fn release_fetch_completion_targets_its_install_and_failed_refresh_keeps_pin() {
    let mut h = harness(true);
    h.add_game("retail", "Air");
    h.add_game("download", "Air");
    h.app.selected_case_id = Some("retail".into());
    h.app.apply_metadata_payload(
        Some("retail"),
        MetadataProviderId::Vndb,
        MetadataPayload::fetched(record("v1", "Air", &[]), None),
    ).unwrap();
    let fetching = h.app.fetch_releases().unwrap().selection;
    assert!(fetching.metadata_busy);
    assert!(fetching.releases_busy);
    let command = h.submitted().unwrap();
    assert!(matches!(&command.kind, MetadataCommandKind::FetchReleases(id) if id == "v1"));
    h.app.selected_case_id = Some("download".into());
    let title = "同じ空の下で、もう一度出会う物語 ～初回限定版～".repeat(3);
    h.complete(command, Ok(MetadataPayload::Releases(vec![MetadataRelease {
        release_id: "r10".into(),
        title: Some(title.clone()),
        released: Some("2000-09-08".into()),
        platforms: vec!["win".into(), "linux".into()],
    }])));
    assert!(h.app.model().unwrap().selection.releases.is_empty());
    h.app.selected_case_id = Some("retail".into());
    let selected = h.app.pin_release("r10").unwrap().selection;
    assert_eq!(selected.releases[0].title, title);
    assert_eq!(selected.releases[0].platforms, ["win", "linux"]);
    assert_eq!(selected.releases[0].released.as_deref(), Some("2000-09-08"));
    h.app.fetch_releases().unwrap();
    let command = h.submitted().unwrap();
    h.complete(command, Err("SHINKI_EMU_METADATA_RATE_LIMITED".into()));
    let selected = h.app.model().unwrap().selection;
    assert_eq!(selected.pinned_release, "r10");
    assert_eq!(selected.releases[0].title, title);
    assert!(!selected.metadata_busy);
    assert!(!selected.releases_busy);
    assert!(!selected.metadata_error);
    assert_eq!(
        selected.release_error,
        shinki_emu_manager_ui_slint::tr!("请求失败，请检查错误信息后重试")
    );
    assert_eq!(h.app.library.game_release("download").unwrap(), None);
}

#[test]
fn chinese_locale_defaults_to_nextmoe_and_auto_links_work() {
    use shinki_emu_manager_ui_slint::i18n;

    let original_locale = i18n::current();
    let _ = i18n::apply("zh-CN");
    let mut h = harness(true);
    h.app.primary_metadata_provider = "auto".into();
    assert_eq!(
        h.app.effective_primary_metadata_provider(),
        MetadataProviderId::Nextmoe
    );
    h.add_game("clannad", "CLANNAD");
    h.app.enqueue_auto_link().unwrap();
    let search = h.submitted().unwrap();
    assert_eq!(search.provider, MetadataProviderId::Nextmoe);
    let mut nextmoe_record = record("86", "クラナド", &["CLANNAD"]);
    nextmoe_record.provider = MetadataProviderId::Nextmoe;
    h.complete(search, Ok(MetadataPayload::Search(vec![nextmoe_record.clone()])));
    let fetch = h.submitted().unwrap();
    assert_eq!(fetch.provider, MetadataProviderId::Nextmoe);
    assert!(matches!(&fetch.kind, MetadataCommandKind::Fetch(id) if id == "86"));
    h.complete(
        fetch,
        Ok(MetadataPayload::Fetch(Box::new(WorkMetadata {
            vndb: record("v4", "CLANNAD", &[]),
            nextmoe: Some(nextmoe_record),
            bangumi_subject_id: Some(13),
            cover: None,
        }))),
    );
    let linked = h
        .app
        .library
        .external_identities("clannad")
        .unwrap()
        .into_iter()
        .find(|identity| identity.provider == "nextmoe")
        .map(|identity| identity.remote_id);
    assert_eq!(linked.as_deref(), Some("86"));
    assert_eq!(h.vndb_remote_id("clannad").as_deref(), Some("v4"));

    // Explicit provider override persists and overrides auto locale detection.
    let view = h.app.set_primary_metadata_provider("vndb").unwrap();
    assert_eq!(view.settings.metadata_provider, "vndb");
    assert_eq!(view.settings.effective_metadata_provider, "vndb");
    assert_eq!(
        h.app.effective_primary_metadata_provider(),
        MetadataProviderId::Vndb
    );

    let _ = i18n::apply(original_locale.id());
}
