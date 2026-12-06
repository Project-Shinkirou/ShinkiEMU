use super::*;

fn controller(root: &Path) -> ShinkiEmuManagerController {
    ShinkiEmuManagerController::open_library(root.into(), FrameMailbox::new(), Vec::new()).unwrap()
}

#[test]
#[cfg(not(target_os = "android"))]
fn damaged_core_keeps_manager_available_and_error_visible() {
    let root = tempfile::tempdir().unwrap();
    let core = root.path().join("cores").join("shinki_emu_broken");
    std::fs::create_dir_all(&core).unwrap();
    std::fs::write(
        core.join(format!(
            "shinki_emu_broken.{}",
            std::env::consts::DLL_EXTENSION
        )),
        b"not a dynamic library",
    )
    .unwrap();
    std::fs::write(
        core.join(format!("avcodec-62.{}", std::env::consts::DLL_EXTENSION)),
        b"dependency bytes",
    )
    .unwrap();

    let mut app = controller(root.path());
    app.set_host_wake(std::sync::Arc::new(|| {}));
    super::probe_state_tests::settle_background(&mut app);
    assert!(app.plugin_errors.is_empty(), "ordinary preparation must not attempt native loading");
    assert_eq!(app.registry.descriptors().count(), 0);
    let model = app.model().unwrap();
    let item = model.cores.items.iter().find(|item| item.stem == "shinki_emu_broken").unwrap();
    assert_eq!(item.state, "unavailable");
    assert_eq!(
        item.message,
        shinki_emu_manager_ui_slint::describe_error("SHINKI_EMU_CORE_PACKAGE_MANIFEST").title
    );
    assert!(item.removable);
    assert!(!model.cores.items.iter().any(|item| item.stem == "avcodec-62"));
}

fn add_game(controller: &mut ShinkiEmuManagerController, id: &str) {
    controller
        .library
        .add_game(&GameRecord {
            game_id: id.into(),
            title: "Imported folder".into(),
            user_title: None,
            location: format!("fixtures/{id}"),
            family_id: None,
            content_fingerprint: None,
            added_at_unix_ms: 1,
        })
        .unwrap();
    controller.selected_case_id = Some(id.into());
}

pub(super) fn record() -> MetadataRecord {
    MetadataRecord {
        provider: MetadataProviderId::Vndb,
        remote_id: "v1".into(),
        title: "Search result".into(),
        localized_titles: Vec::new(),
        description: None,
        alternate_titles: vec!["Alias".into()],
        developers: vec!["Developer".into()],
        tags: Vec::new(),
        release_date: Some("2026-01-01".into()),
        platforms: Vec::new(),
        engine: None,
        cover: None,
        sensitive: false,
    }
}

#[test]
fn vndb_association_saves_cross_references_and_keeps_releases_scoped() {
    let root = tempfile::tempdir().unwrap();
    let mut app = controller(root.path());
    add_game(&mut app, "first");
    let (runtime, commands, completions) = MetadataRuntime::scripted();
    app.metadata = runtime;
    app.search_metadata("v1").unwrap();
    let command = commands.try_recv().unwrap();
    assert_eq!(command.provider, MetadataProviderId::Vndb);
    assert!(matches!(command.kind, MetadataCommandKind::Fetch(id) if id == "v1"));
    let mut nextmoe = record();
    nextmoe.provider = MetadataProviderId::Nextmoe;
    nextmoe.remote_id = "86".into();
    completions.send(crate::metadata_runtime::MetadataCompletion {
        request_id: command.request_id,
        case_identity: command.case_identity,
        provider: command.provider,
        result: Ok(MetadataPayload::Fetch(Box::new(WorkMetadata {
            vndb: record(),
            nextmoe: Some(nextmoe),
            bangumi_subject_id: Some(13),
            cover: None,
        }))),
    }).unwrap();
    app.poll_metadata().unwrap();
    let linked = app.library.external_identities("first").unwrap();
    let ids: Vec<_> = linked.iter()
        .map(|identity| (identity.provider.as_str(), identity.remote_id.as_str()))
        .collect();
    assert_eq!(ids, [("bangumi", "13"), ("nextmoe", "86"), ("vndb", "v1")]);

    releases(&mut app, "first", r#"[{"release_id":"r10","title":"Retail","released":null,"platforms":[]}]"#);
    app.pin_release("r10").unwrap();
    app.link_work("first", WorkMetadata {
        vndb: record(),
        nextmoe: None,
        bangumi_subject_id: None,
        cover: None,
    }).unwrap();
    assert_eq!(app.model().unwrap().selection.pinned_release, "r10");
    assert_eq!(app.library.external_identities("first").unwrap().len(), 3);

    let conflict = app.link_work("first", WorkMetadata {
        vndb: record(),
        nextmoe: None,
        bangumi_subject_id: Some(14),
        cover: None,
    });
    assert_eq!(conflict.unwrap_err(), "SHINKI_EMU_METADATA_ASSOCIATION_CONFLICT");
    assert_eq!(app.model().unwrap().selection.pinned_release, "r10");

    let mut new_work = record();
    new_work.remote_id = "v5".into();
    app.link_work("first", WorkMetadata {
        vndb: new_work,
        nextmoe: None,
        bangumi_subject_id: None,
        cover: None,
    }).unwrap();
    let selection = app.model().unwrap().selection;
    assert_eq!(selection.vndb_id, "v5");
    assert!(selection.pinned_release.is_empty());
    assert!(selection.releases.is_empty());
    assert_eq!(app.library.external_identities("first").unwrap().len(), 1);
    app.unlink_identity().unwrap();
    assert!(!app.model().unwrap().selection.has_work_link);
}

#[test]
fn legacy_provider_link_needs_a_confirmed_reference_before_adding_vid() {
    let root = tempfile::tempdir().unwrap();
    let mut app = controller(root.path());
    add_game(&mut app, "first");
    let mut nextmoe = record();
    nextmoe.provider = MetadataProviderId::Nextmoe;
    nextmoe.remote_id = "86".into();
    app.link_metadata("first", MetadataProviderId::Nextmoe, nextmoe.clone(), None).unwrap();
    let previous = app.library.external_identities("first").unwrap();
    let unconfirmed = app.link_work("first", WorkMetadata {
        vndb: record(),
        nextmoe: None,
        bangumi_subject_id: None,
        cover: None,
    });
    assert_eq!(unconfirmed.unwrap_err(), "SHINKI_EMU_METADATA_ASSOCIATION_CONFLICT");
    assert_eq!(app.library.external_identities("first").unwrap(), previous);
    app.link_work("first", WorkMetadata {
        vndb: record(),
        nextmoe: Some(nextmoe),
        bangumi_subject_id: Some(13),
        cover: None,
    }).unwrap();
    assert_eq!(app.model().unwrap().selection.vndb_id, "v1");
}

#[test]
fn metadata_candidates_cannot_link_another_selected_game() {
    let root = tempfile::tempdir().unwrap();
    let mut app = controller(root.path());
    add_game(&mut app, "first");
    app.apply_metadata_payload(
        Some("first"),
        MetadataProviderId::Vndb,
        MetadataPayload::Search(vec![record()]),
    )
    .unwrap();
    let candidate = app.model().unwrap().selection.matches[0].id.clone();
    add_game(&mut app, "second");
    assert!(app.model().unwrap().selection.matches.is_empty());
    assert_eq!(
        app.accept_match(&candidate).unwrap_err(),
        "SHINKI_EMU_METADATA_MATCH_GAME_MISMATCH"
    );
    assert!(app.pending_metadata.is_empty());
    assert!(app.library.external_identities("first").unwrap().is_empty());
}

#[test]
fn metadata_search_rejects_invalid_input_and_overlapping_requests() {
    let root = tempfile::tempdir().unwrap();
    let mut app = controller(root.path());
    add_game(&mut app, "first");
    assert!(app.search_metadata("   ").is_err());
    assert!(app.search_metadata(&"x".repeat(257)).is_err());
    assert!(app.pending_metadata.is_empty());
    app.pending_metadata.insert(
        "existing".into(),
        PendingMetadata {
            game_id: Some("first".into()),
            fetching_releases: false,
        },
    );
    assert_eq!(
        app.search_metadata("Title").unwrap_err(),
        "SHINKI_EMU_METADATA_REQUEST_PENDING"
    );
    assert_eq!(
        app.unlink_identity().unwrap_err(),
        "SHINKI_EMU_METADATA_REQUEST_PENDING"
    );
    assert!(app.model().unwrap().selection.metadata_busy);
}

#[test]
fn metadata_linked_title_persists_and_unlink_hides_stale_snapshot() {
    let root = tempfile::tempdir().unwrap();
    {
        let mut app = controller(root.path());
        add_game(&mut app, "first");
        app.apply_metadata_payload(
            Some("first"),
            MetadataProviderId::Vndb,
            MetadataPayload::fetched(record(), None),
        )
        .unwrap();
        assert_eq!(app.model().unwrap().selection.game.title, "Search result");
        assert_eq!(app.model().unwrap().library.games[0].title, "Search result");
        app.search_query = "Search result".into();
        assert_eq!(app.model().unwrap().library.games.len(), 1);
    }
    let mut app = controller(root.path());
    app.selected_case_id = Some("first".into());
    assert_eq!(app.model().unwrap().selection.game.title, "Search result");
    app.library
        .set_game_user_title("first", Some("My title"))
        .unwrap();
    assert_eq!(app.model().unwrap().selection.game.title, "My title");
    app.library.set_game_user_title("first", None).unwrap();
    app.unlink_identity().unwrap();
    assert_eq!(app.model().unwrap().selection.game.title, "Imported folder");
    assert!(
        app.metadata_record("first", MetadataProviderId::Vndb)
            .unwrap()
            .is_none()
    );
    assert_eq!(
        app.refresh_metadata().unwrap_err(),
        "SHINKI_EMU_METADATA_NOT_LINKED"
    );
}

#[test]
fn cached_work_titles_follow_live_language_without_changing_identity() {
    use shinki_emu_manager_ui_slint::{ManagerWindow, i18n};
    use slint::platform::{
        Platform, WindowAdapter,
        software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
    };

    struct SoftwarePlatform;
    impl Platform for SoftwarePlatform {
        fn create_window_adapter(
            &self,
        ) -> Result<std::rc::Rc<dyn WindowAdapter>, slint::PlatformError> {
            Ok(MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer))
        }
    }

    slint::platform::set_platform(Box::new(SoftwarePlatform)).unwrap();
    let _window = ManagerWindow::new().unwrap();
    let original_locale = i18n::current();
    let root = tempfile::tempdir().unwrap();
    let mut app = controller(root.path());
    let (runtime, commands, _completions) = MetadataRuntime::scripted();
    app.metadata = runtime;
    add_game(&mut app, "first");
    add_game(&mut app, "legacy");

    let cached_record = |title: &str, titles| {
        let mut record = serde_json::to_value(record()).unwrap();
        record["title"] = serde_json::json!(title);
        if let Some(titles) = titles {
            record["localized_titles"] = titles;
        }
        serde_json::from_value::<MetadataRecord>(record).unwrap()
    };
    let vndb = cached_record(
        "Original work",
        Some(serde_json::json!([
            {"language": "en", "title": "English Work", "official": true},
            {"language": "ja", "title": "日本語の作品", "main": true},
            {"language": "zh-Hant", "title": "繁體作品"}
        ])),
    );
    app.link_metadata("first", MetadataProviderId::Vndb, vndb, None)
        .unwrap();
    let mut bangumi = cached_record(
        "Bangumi original",
        Some(serde_json::json!([{"language": "zh", "title": "简体作品"}])),
    );
    bangumi.provider = MetadataProviderId::Bangumi;
    bangumi.remote_id = "17".into();
    app.link_metadata("first", MetadataProviderId::Bangumi, bangumi, None)
        .unwrap();
    app.link_metadata(
        "legacy",
        MetadataProviderId::Vndb,
        cached_record("Midway", None),
        None,
    )
    .unwrap();

    app.selected_case_id = Some("first".into());
    app.patch_game_id = Some("first".into());
    releases(
        &mut app,
        "first",
        r#"[{"release_id":"r17","title":"Retail release","released":null,"platforms":[]}]"#,
    );
    app.pin_release("r17").unwrap();
    let identities = app.library.external_identities("first").unwrap();
    for (locale, expected, first_card) in [
        ("en", "English Work", "first"),
        ("ja", "日本語の作品", "legacy"),
        ("zh-CN", "简体作品", "legacy"),
    ] {
        let mut settings = app.appearance.clone();
        settings.language = locale.into();
        let model = app.set_appearance(settings).unwrap();
        assert_eq!(model.selection.game.title, expected);
        assert_eq!(model.selection.game.folder_name, "first");
        assert_eq!(model.selection.game.release_title, "Retail release");
        assert_eq!(model.patch.game.title, expected);
        assert_eq!(model.library.games[0].id, first_card);
        assert!(model.library.games.iter().any(|card| card.title == expected));
        assert!(model.library.games.iter().any(|card| card.title == "Midway"));
        assert_eq!(model.selection.pinned_release, "r17");
        assert_eq!(model.selection.releases[0].title, "Retail release");
    }

    for query in ["ALIAS", "original work", "english work", "imported folder"] {
        app.search_query = query.into();
        app.patch_query = query.into();
        let model = app.model().unwrap();
        assert!(model.library.games.iter().any(|card| card.id == "first"));
        assert!(model.patch.games.iter().any(|card| card.id == "first"));
    }
    app.library.set_game_user_title("first", Some("My title")).unwrap();
    let mut settings = app.appearance.clone();
    settings.language = "en".into();
    let model = app.set_appearance(settings).unwrap();
    assert_eq!(model.selection.game.title, "My title");
    assert_eq!(model.selection.game.folder_name, "first");
    assert_eq!(model.patch.game.title, "My title");
    assert_eq!(app.game("first").unwrap().title, "Imported folder");
    assert_eq!(app.library.external_identities("first").unwrap(), identities);
    assert!(commands.try_recv().is_err());
    i18n::apply(original_locale.id());
}

#[test]
fn translation_enabled_persists_with_default_online_access() {
    let root = tempfile::tempdir().unwrap();
    {
        let mut app = controller(root.path());
        add_game(&mut app, "first");
        let profile = TranslationProfile {
            model: "model".into(),
            ..TranslationProfile::default()
        };
        app.library.set_translation_profile(&profile).unwrap();
    }
    {
        let mut app = controller(root.path());
        app.set_translation_enabled(true).unwrap();
    }
    let app = controller(root.path());
    assert!(app.translation_enabled);
    assert!(app.launch_translation_profile().unwrap().is_some());
}

fn releases(app: &mut ShinkiEmuManagerController, game_id: &str, json: &str) {
    app.apply_metadata_payload(
        Some(game_id),
        MetadataProviderId::Vndb,
        MetadataPayload::Releases(serde_json::from_str(json).unwrap()),
    )
    .unwrap();
}

#[test]
fn release_selection_preserves_localized_details_and_duplicate_title_identity() {
    let root = tempfile::tempdir().unwrap();
    let mut app = controller(root.path());
    add_game(&mut app, "first");
    let title = "樱花飘落的季节、与你重逢的故事 ～初回限定纪念特别发行版本～".repeat(4);
    let payload = serde_json::json!([
        {"release_id":"r10", "title":title, "released":"2026-10-31", "platforms":["win","linux"]},
        {"release_id":"r11", "title":title, "released":"2025-01-01", "platforms":["mac"]}
    ]);
    releases(&mut app, "first", &payload.to_string());
    let selection = app.model().unwrap().selection;
    assert_eq!(selection.releases.len(), 2);
    assert_eq!(selection.releases[0].title, title);
    assert_eq!(selection.releases[0].platforms, ["win", "linux"]);
    assert_eq!(selection.releases[0].released.as_deref(), Some("2026-10-31"));
    assert_eq!(selection.releases[1].title, title);
    assert_eq!(selection.releases[1].platforms, ["mac"]);
    assert_eq!(selection.releases[1].released.as_deref(), Some("2025-01-01"));
    let pinned = app.pin_release("r11").unwrap().selection;
    assert_eq!(pinned.pinned_release, "r11");
    assert_eq!(app.library.game_release("first").unwrap().unwrap().title, title);
    assert_eq!(app.pin_release("r12").unwrap_err(), "SHINKI_EMU_VNDB_RELEASE_INVALID");
    assert_eq!(app.model().unwrap().selection.pinned_release, "r11");
}

#[test]
fn release_selection_keeps_unknown_metadata_empty_and_allows_unpin() {
    let root = tempfile::tempdir().unwrap();
    let mut app = controller(root.path());
    add_game(&mut app, "first");
    releases(&mut app, "first", "[]");
    assert!(app.model().unwrap().selection.releases.is_empty());
    releases(&mut app, "first",
        r#"[{"release_id":"r10","title":null,"released":null,"platforms":[]}]"#);
    let selection = app.pin_release("r10").unwrap().selection;
    assert_eq!(selection.releases[0].release_id, "r10");
    assert!(selection.releases[0].title.is_empty());
    assert!(selection.game.release_title.is_empty());
    assert!(selection.releases[0].platforms.is_empty());
    assert_eq!(selection.releases[0].released, None);
    assert!(app.pin_release("").unwrap().selection.pinned_release.is_empty());
    assert_eq!(app.library.game_release("first").unwrap(), None);
}

#[test]
fn pinned_release_keeps_cached_details_when_refresh_omits_it() {
    let root = tempfile::tempdir().unwrap();
    let mut app = controller(root.path());
    add_game(&mut app, "first");
    releases(&mut app, "first",
        r#"[{"release_id":"r10","title":"初回限定版","released":"2000-09-08","platforms":["win"]}]"#);
    let pinned = app.pin_release("r10").unwrap().selection;
    releases(&mut app, "first", "[]");
    let refreshed = app.model().unwrap().selection;
    assert_eq!(refreshed.pinned_release, "r10");
    assert_eq!(refreshed.releases, pinned.releases);
    releases(&mut app, "first",
        r#"[{"release_id":"r10","title":"初回限定版・更新","released":null,"platforms":[]}]"#);
    let refreshed = app.model().unwrap().selection;
    assert_eq!(refreshed.pinned_release, "r10");
    assert_eq!(refreshed.releases.len(), 1);
    assert_eq!(refreshed.releases[0].title, "初回限定版・更新");
    assert_eq!(refreshed.game.release_title, "初回限定版・更新");
    assert_eq!(refreshed.releases[0].released, None);
    assert!(refreshed.releases[0].platforms.is_empty());
}

#[test]
fn older_persisted_pin_is_selectable_without_inventing_release_details() {
    let root = tempfile::tempdir().unwrap();
    {
        let mut app = controller(root.path());
        add_game(&mut app, "first");
        app.library.set_game_release("first", Some(&GameRelease {
            release_id: "r10".into(),
            title: String::new(),
        })).unwrap();
    }
    let mut app = controller(root.path());
    app.selected_case_id = Some("first".into());
    releases(&mut app, "first", "[]");
    let selection = app.model().unwrap().selection;
    assert_eq!(selection.pinned_release, "r10");
    assert_eq!(selection.releases.len(), 1);
    assert_eq!(selection.releases[0].release_id, "r10");
    assert!(selection.releases[0].title.is_empty());
    assert!(selection.releases[0].platforms.is_empty());
    assert_eq!(selection.releases[0].released, None);
    assert_eq!(app.pin_release("r10").unwrap().selection.releases, selection.releases);
    assert!(app.pin_release("").unwrap().selection.releases.is_empty());
}

#[test]
fn release_cache_and_pins_are_isolated_between_installed_copies() {
    let root = tempfile::tempdir().unwrap();
    let mut app = controller(root.path());
    for id in ["retail", "download"] {
        add_game(&mut app, id);
        app.apply_metadata_payload(
            Some(id), MetadataProviderId::Vndb,
            MetadataPayload::fetched(record(), None),
        ).unwrap();
    }
    releases(&mut app, "retail",
        r#"[{"release_id":"r10","title":"Retail","released":"2000-09-08","platforms":["win"]}]"#);
    releases(&mut app, "download",
        r#"[{"release_id":"r11","title":"Download","released":null,"platforms":[]}]"#);
    app.selected_case_id = Some("retail".into());
    let retail = app.pin_release("r10").unwrap().selection;
    app.selected_case_id = Some("download".into());
    assert_eq!(app.pin_release("r10").unwrap_err(), "SHINKI_EMU_VNDB_RELEASE_INVALID");
    assert!(app.model().unwrap().selection.pinned_release.is_empty());
    let download = app.pin_release("r11").unwrap().selection;
    releases(&mut app, "retail", "[]");
    assert_eq!(app.model().unwrap().selection.releases, download.releases);
    app.pin_release("").unwrap();
    app.selected_case_id = Some("retail".into());
    let selection = app.model().unwrap().selection;
    assert_eq!(selection.pinned_release, "r10");
    assert_eq!(selection.releases, retail.releases);
    drop(app);
    let mut app = controller(root.path());
    app.selected_case_id = Some("retail".into());
    let selection = app.model().unwrap().selection;
    assert_eq!(selection.pinned_release, "r10");
    assert_eq!(selection.releases[0].title, "Retail");
    assert_eq!(selection.game.folder_name, "retail");
    assert_eq!(selection.game.release_title, "Retail");
    assert_eq!(selection.releases[0].released, None);
    assert!(selection.releases[0].platforms.is_empty());
    app.selected_case_id = Some("download".into());
    assert!(app.model().unwrap().selection.pinned_release.is_empty());
    assert!(app.model().unwrap().selection.releases.is_empty());
    assert!(app.model().unwrap().selection.game.release_title.is_empty());
}
