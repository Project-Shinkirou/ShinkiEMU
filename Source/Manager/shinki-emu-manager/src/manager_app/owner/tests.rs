use super::*;

#[test]
fn full_command_queue_keeps_input_events() {
    let data_dir = tempfile::tempdir().unwrap();
    let owner = FamilyOwner::new(data_dir.path().to_path_buf(), FrameMailbox::new());
    let mut accepted = 0;
    for _ in 0..COMMAND_CAPACITY + 4 {
        if owner.action(1, 0).is_ok() {
            accepted += 1;
        }
    }
    assert_eq!(accepted, COMMAND_CAPACITY);
    owner
        .events(1, vec![FamilyEvent::WindowFocused { focused: true }])
        .unwrap();
    let slot = owner.events.lock();
    assert_eq!(slot.epoch, 1);
    assert_eq!(slot.events.len(), 1);
}

#[test]
fn close_delivers_input_that_is_still_queued() {
    let data_dir = tempfile::tempdir().unwrap();
    let mut owner = FamilyOwner::new(data_dir.path().to_path_buf(), FrameMailbox::new());
    let commands = owner.test_commands();
    owner
        .events(7, vec![FamilyEvent::WindowFocused { focused: true }])
        .unwrap();
    owner
        .close(7, vec![FamilyEvent::WindowFocused { focused: false }])
        .unwrap();
    let (epoch, events) = loop {
        match commands.recv_timeout(Duration::from_secs(1)).unwrap() {
            Command::Close { epoch, events } => break (epoch, events),
            Command::Events | Command::Presentation => {}
            _ => panic!("unexpected command before close"),
        }
    };
    assert_eq!(epoch, 7);
    assert_eq!(
        events,
        vec![
            FamilyEvent::WindowFocused { focused: true },
            FamilyEvent::WindowFocused { focused: false },
        ]
    );
    assert!(owner.events.lock().events.is_empty());
}
