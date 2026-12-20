use crate::{
    FamilyProviderRegistry, NativeCancellation, NativeOpenRequest,
    model::{FramePoll, ProbeRequest, WindowState, allocate_session_epoch},
    no_host_services,
    test_native::{self, Fixture},
};

fn request() -> NativeOpenRequest {
    let epoch = allocate_session_epoch().unwrap();
    let cancellation = NativeCancellation::new(epoch);
    NativeOpenRequest {
        null_audio: false,
        game_path: ".".into(),
        session_epoch: epoch,
        configuration: Vec::new(),
        initial_window: WindowState {
            width: 1,
            height: 1,
            scale_factor: 1.0,
            focused: true,
            visible: true,
            suspended: false,
        },
        host: no_host_services(&cancellation),
        text_async: None,
        caption: None,
        view: None,
        gpu_scene: None,
        cancellation,
        render_extent: None,
    }
}

#[test]
fn pointer_cancel_negotiates_without_changing_real_clicks_or_legacy_release() {
    use crate::model::{FamilyEvent, KeyState, PointerButton};

    for supported in [true, false] {
        let mut fixture = Fixture::new("pointer-cancel", "fixture", "fixture");
        fixture.pointer_cancel = supported;
        let calls = fixture.calls.clone();
        let mut plugin = test_native::install(0, fixture);
        let mut session = plugin.open(request()).unwrap();
        let button = |state| FamilyEvent::PointerButton {
            button: PointerButton::Primary,
            state,
            displayed: None,
        };
        session
            .input(
                &[
                    button(KeyState::Pressed),
                    FamilyEvent::PointerCancel {
                        button: PointerButton::Primary,
                        legacy_position: Some((8.0, 9.0)),
                        displayed: None,
                    },
                    button(KeyState::Pressed),
                    button(KeyState::Released),
                ],
                None,
            )
            .unwrap();
        let calls = calls.lock();
        let events: Vec<_> = calls
            .iter()
            .filter(|call| call.name == "input")
            .map(|call| call.key.as_str())
            .collect();
        let expected: &[&str] = if supported {
            &["button:1:1", "cancel:1", "button:1:1", "button:1:0"]
        } else {
            &[
                "button:1:1",
                "pointer-move",
                "button:1:0",
                "button:1:1",
                "button:1:0",
            ]
        };
        assert_eq!(events, expected);
    }
}

#[test]
fn one_explicit_owner_spans_reopen_and_cpu_lease_outlives_its_destruction() {
    let mut fixture = Fixture::new("owner-lifetime", "fixture", "fixture");
    fixture.module_owner = true;
    let calls = fixture.calls.clone();
    let mut plugin = test_native::install(0, fixture);
    let mut retained = None;
    for _ in 0..2 {
        let mut session = plugin.open(request()).unwrap();
        assert_eq!(
            plugin.shutdown().unwrap_err().code(),
            "SHINKI_EMU_MODULE_OWNER_BUSY"
        );
        let FramePoll::Ready(frame) = session.acquire_frame(None).unwrap() else {
            panic!("fixture frame missing")
        };
        retained = Some(frame);
        session.close().unwrap();
        assert!(
            !calls
                .lock()
                .iter()
                .any(|call| call.name == "module_destroy")
        );
        // A closed Rust session object must no longer retain the module owner.
        drop(session);
    }
    plugin.shutdown().unwrap();
    plugin.shutdown().unwrap();
    assert_eq!(retained.unwrap().pixels().unwrap(), &[23, 45, 67, 255]);
    assert_eq!(
        plugin
            .probe(ProbeRequest {
                game_path: ".".into()
            })
            .unwrap_err()
            .code(),
        "SHINKI_EMU_MODULE_CLOSED"
    );
    let calls = calls.lock();
    assert_eq!(
        calls
            .iter()
            .filter(|call| call.name == "module_create")
            .count(),
        1
    );
    assert_eq!(
        calls
            .iter()
            .filter(|call| call.name == "module_use")
            .count(),
        2
    );
    assert_eq!(
        calls
            .iter()
            .filter(|call| call.name == "module_destroy")
            .count(),
        1
    );
    assert_eq!(calls.last().unwrap().name, "module_destroy");
    assert!(
        calls
            .iter()
            .all(|call| call.thread == std::thread::current().id())
    );
}

#[test]
fn last_session_reference_defers_destroy_after_registry_handle_drop() {
    let mut fixture = Fixture::new("deferred-owner", "fixture", "fixture");
    fixture.module_owner = true;
    let calls = fixture.calls.clone();
    let mut plugin = test_native::install(0, fixture);
    let mut session = plugin.open(request()).unwrap();
    drop(plugin);
    assert!(
        !calls
            .lock()
            .iter()
            .any(|call| call.name == "module_destroy")
    );
    session.close().unwrap();
    let calls = calls.lock();
    let close = calls.iter().position(|call| call.name == "close").unwrap();
    let destroy = calls
        .iter()
        .position(|call| call.name == "module_destroy")
        .unwrap();
    assert!(close < destroy);
    assert_eq!(destroy + 1, calls.len());
}

#[test]
fn failed_create_destroys_nonnull_partial_owner_once() {
    let mut fixture = Fixture::new("failed-owner", "fixture", "fixture");
    fixture.module_owner = true;
    fixture.owner_create_error = true;
    let calls = fixture.calls.clone();
    let result = test_native::try_install(0, fixture);
    assert!(
        matches!(result, Err(crate::FamilyLoadError::ProviderError(error)) if error.code() == "SHINKI_EMU_TEST_MODULE_CREATE")
    );
    let calls = calls.lock();
    assert_eq!(
        calls
            .iter()
            .filter(|call| call.name == "module_destroy")
            .count(),
        1
    );
    assert!(!calls.iter().any(|call| call.name == "open"));
}

#[test]
fn destroy_error_consumes_owner_and_does_not_skip_other_modules() {
    let mut failing = Fixture::new("owner-a", "fixture", "fixture");
    failing.module_owner = true;
    failing.owner_destroy_error = true;
    let first = failing.calls.clone();
    let mut other = Fixture::new("owner-b", "fixture", "fixture");
    other.module_owner = true;
    let second = other.calls.clone();
    let mut registry = FamilyProviderRegistry::new();
    registry
        .register_provider(test_native::install(0, failing))
        .unwrap();
    registry
        .register_provider(test_native::install(1, other))
        .unwrap();
    assert_eq!(
        registry.shutdown().unwrap_err().diagnostic_code(),
        "SHINKI_EMU_TEST_MODULE_DESTROY"
    );
    registry.shutdown().unwrap();
    assert_eq!(
        first
            .lock()
            .iter()
            .filter(|call| call.name == "module_destroy")
            .count(),
        1
    );
    assert_eq!(
        second
            .lock()
            .iter()
            .filter(|call| call.name == "module_destroy")
            .count(),
        1
    );
    assert!(registry.descriptors().next().is_none());
}

#[test]
fn unsupported_extension_passes_null_without_creating_a_dummy_owner() {
    let fixture = Fixture::new("ownerless", "fixture", "fixture");
    let calls = fixture.calls.clone();
    let mut plugin = test_native::install(0, fixture);
    let mut session = plugin.open(request()).unwrap();
    session.close().unwrap();
    plugin.shutdown().unwrap();
    assert!(
        !calls
            .lock()
            .iter()
            .any(|call| call.name.starts_with("module_"))
    );
}

#[test]
fn close_error_still_releases_the_session_reference_before_owner_shutdown() {
    let mut fixture = Fixture::new("failed-close-owner", "fixture", "fixture");
    fixture.module_owner = true;
    fixture.close_error = true;
    let calls = fixture.calls.clone();
    let mut plugin = test_native::install(0, fixture);
    let mut session = plugin.open(request()).unwrap();
    assert_eq!(session.close().unwrap_err().code(), "SHINKI_EMU_TEST_CLOSE");
    plugin.shutdown().unwrap();
    assert_eq!(calls.lock().last().unwrap().name, "module_destroy");
    session.close().unwrap();
    assert_eq!(
        calls
            .lock()
            .iter()
            .filter(|call| call.name == "module_destroy")
            .count(),
        1
    );
}

#[test]
fn pause_requires_opt_in_and_never_falls_back_to_control() {
    for supported in [false, true] {
        let mut fixture = Fixture::new("pause", "fixture", "fixture");
        fixture.presentation_extensions = supported;
        let calls = fixture.calls.clone();
        let mut plugin = test_native::install(0, fixture);
        assert_eq!(
            plugin
                .extensions()
                .contains(&crate::FamilyExtension::SessionPause),
            supported
        );
        let mut session = plugin.open(request()).unwrap();
        for command in [
            shinki_emu_abi::CONTROL_PAUSE,
            shinki_emu_abi::CONTROL_RESUME,
        ] {
            assert_eq!(session.control(command).is_ok(), supported);
        }
        let calls = calls.lock();
        assert!(!calls.iter().any(|call| call.name == "control"));
        let values = calls
            .iter()
            .filter(|call| call.name == "session_pause")
            .map(|call| call.key.as_str())
            .collect::<Vec<_>>();
        assert_eq!(values, if supported { vec!["1", "0"] } else { vec![] });
    }
}

#[test]
fn optional_presentation_requests_reach_supported_cores_and_skip_legacy_cores() {
    use crate::FamilyExtension;

    for supported in [false, true] {
        let mut fixture = Fixture::new("presentation", "fixture", "fixture");
        fixture.presentation_extensions = supported;
        let calls = fixture.calls.clone();
        let mut plugin = test_native::install(0, fixture);
        assert_eq!(
            plugin.extensions().contains(&FamilyExtension::FramePacing),
            supported
        );
        assert_eq!(
            plugin
                .extensions()
                .contains(&FamilyExtension::DynamicRenderExtent),
            supported
        );
        let mut session = plugin.open(request()).unwrap();
        session
            .update_frame_pacing(shinki_emu_abi::FramePacingHint {
                minimum_interval_ns: 16_666_667,
                ..Default::default()
            })
            .unwrap();
        session.request_render_extent(1280, 720).unwrap();
        let calls = calls.lock();
        assert_eq!(
            calls
                .iter()
                .any(|call| call.name == "frame_pacing" && call.key == "16666667"),
            supported
        );
        assert_eq!(
            calls
                .iter()
                .any(|call| call.name == "dynamic_extent" && call.key == "1280x720"),
            supported
        );
    }
}

#[test]
fn mixed_audio_is_passed_only_to_negotiated_cores() {
    for enabled in [false, true] {
        let mut fixture = Fixture::new("pcm", "fixture", "fixture");
        fixture.audio_output = enabled;
        let calls = fixture.calls.clone();
        let mut plugin = test_native::install(0, fixture);
        let mut req = request();
        req.null_audio = true;
        let mut session = plugin.open(req).unwrap();
        assert_eq!(
            calls.lock().iter().filter(|e| e.name == "audio").count(),
            usize::from(enabled)
        );
        session.close().unwrap();
    }
}

#[test]
fn routed_input_is_optional_ordered_and_back_is_consumed_once() {
    use crate::model::FamilyEvent;
    use shinki_emu_abi as abi;
    for supported in [true, false] {
        let mut fixture = Fixture::new("input-profile", "fixture", "fixture");
        fixture.routed_input = supported;
        let calls = fixture.calls.clone();
        let mut plugin = test_native::install(0, fixture);
        assert_eq!(plugin.input_profile().prefer_touch(), supported);
        assert_eq!(plugin.input_profile().back(), supported);
        let mut session = plugin.open(request()).unwrap();
        let event = |kind, id, code| {
            FamilyEvent::Routed(abi::RoutedInput {
                kind,
                id,
                code,
                displayed: abi::FrameIdentity {
                    generation: 7,
                    ..Default::default()
                },
                ..Default::default()
            })
        };
        session
            .input(
                &[
                    event(abi::INPUT_CONTACT, 5, abi::CONTACT_DOWN),
                    FamilyEvent::PointerMove {
                        x: 1.,
                        y: 2.,
                        displayed: None,
                    },
                    event(abi::INPUT_BACK, 1, 0),
                ],
                None,
            )
            .unwrap();
        assert!(!session.take_back_fallback());
        session
            .input(&[event(abi::INPUT_BACK, 0, 0)], None)
            .unwrap();
        assert_eq!(session.take_back_fallback(), supported);
        assert!(!session.take_back_fallback());
        let calls = calls.lock();
        let events: Vec<_> = calls
            .iter()
            .filter(|c| matches!(c.name, "routed" | "input"))
            .map(|c| c.key.as_str())
            .collect();
        if supported {
            assert_eq!(events, ["1:5:1:7", "pointer-move", "4:1:0:7", "4:0:0:7"])
        } else {
            assert_eq!(events, ["pointer-move"])
        }
    }
}

#[test]
fn escape_uses_only_the_negotiated_path_and_preserves_legacy_fallback() {
    use crate::model::{FamilyEvent, KeyCode, KeyModifiers, KeyState};
    for (support, consumed) in [(false, false), (true, false), (true, true)] {
        let mut fixture = Fixture::new("navigation", "fixture", "fixture");
        fixture.routed_input = support;
        fixture.consume_escape = consumed;
        let calls = fixture.calls.clone();
        let mut plugin = test_native::install(0, fixture);
        let mut session = plugin.open(request()).unwrap();
        let keys = [KeyState::Pressed, KeyState::Repeated, KeyState::Released].map(|state| {
            FamilyEvent::Key {
                code: KeyCode::Escape,
                state,
                modifiers: KeyModifiers {
                    shift: false,
                    control: false,
                    alt: false,
                    super_key: false,
                },
                logical: None,
            }
        });
        session.input(&keys, None).unwrap();
        let calls = calls.lock();
        assert_eq!(
            calls.iter().filter(|c| c.name == "routed").count(),
            support as usize
        );
        assert_eq!(
            calls.iter().filter(|c| c.name == "input").count(),
            if consumed { 0 } else { 3 }
        );
        assert!(!session.take_back_fallback());
    }
}
