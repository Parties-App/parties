use super::*;

const V: Key = Key::Code(0x56);
const G: Key = Key::Code(0x47);
const M: Key = Key::Code(0x4D);

fn chord(modifiers: Modifiers, keys: &[Key]) -> Chord {
    Chord::new(modifiers, keys).expect("a chord")
}

#[test]
fn which_chords_are_watched_follows_the_settings_and_the_input_mode() {
    let mut settings = HotkeySettings::default();
    let actions = |settings: &HotkeySettings, mode| -> Vec<HotkeyAction> {
        registered(settings, mode)
            .into_iter()
            .map(|binding| binding.action)
            .collect()
    };
    // A new installation: nothing, in either mode.
    for mode in [InputMode::VoiceActivity, InputMode::PushToTalk] {
        assert_eq!(actions(&settings, mode), []);
    }
    // With a chord for each, only the held ones go by the mode.
    for (action, code) in HotkeyAction::ALL.iter().zip(0x41..) {
        settings.set(*action, Some(chord(Modifiers::ALT, &[Key::Code(code)])));
    }
    assert_eq!(
        actions(&settings, InputMode::VoiceActivity),
        [
            HotkeyAction::ToggleMute,
            HotkeyAction::ToggleDeafen,
            HotkeyAction::ToggleScreenShare,
            HotkeyAction::ShareActiveWindow,
            HotkeyAction::ToggleCamera,
            HotkeyAction::DiagnosticsOverlay,
            HotkeyAction::PushToMute,
        ]
    );
    assert_eq!(
        actions(&settings, InputMode::PushToTalk),
        [
            HotkeyAction::PushToTalk,
            HotkeyAction::ToggleMute,
            HotkeyAction::ToggleDeafen,
            HotkeyAction::ToggleScreenShare,
            HotkeyAction::ShareActiveWindow,
            HotkeyAction::ToggleCamera,
            HotkeyAction::DiagnosticsOverlay,
        ]
    );
    // The user takes one away and changes another.
    settings.set(HotkeyAction::ToggleMute, None);
    settings.set(
        HotkeyAction::ToggleCamera,
        Some(chord(Modifiers::ALT, &[G])),
    );
    let watched = registered(&settings, InputMode::VoiceActivity);
    let of = |action| watched.iter().find(|binding| binding.action == action);
    assert_eq!(of(HotkeyAction::ToggleMute), None);
    assert_eq!(
        of(HotkeyAction::ToggleCamera).map(|binding| &binding.chord),
        Some(&chord(Modifiers::ALT, &[G]))
    );
}

#[test]
fn a_capture_ends_with_its_page_its_focus_or_its_time() {
    let second = Duration::from_secs(1);
    assert!(!capture_ends(Duration::ZERO, true, true));
    assert!(!capture_ends(CAPTURE_TIMEOUT - second, true, true));
    assert!(capture_ends(CAPTURE_TIMEOUT, true, true), "ten seconds");
    assert!(capture_ends(second, false, true), "the focus went");
    assert!(capture_ends(second, true, false), "the page went");
    assert_eq!(CAPTURE_TIMEOUT, Duration::from_secs(10));
}

#[test]
fn a_chord_has_one_holder_at_most() {
    let mut settings = HotkeySettings::default();
    let mute = chord(Modifiers::CTRL.with(Modifiers::SHIFT), &[M]);
    settings.set(HotkeyAction::ToggleMute, Some(mute.clone()));
    assert_eq!(
        holder_of(&settings, HotkeyAction::ToggleCamera, &mute),
        Some(HotkeyAction::ToggleMute)
    );
    // An action is not in its own way.
    assert_eq!(holder_of(&settings, HotkeyAction::ToggleMute, &mute), None);
    // Nobody holds keys nobody has; an action without keys holds nothing.
    let free = chord(Modifiers::ALT, &[G]);
    assert_eq!(
        holder_of(&settings, HotkeyAction::ToggleCamera, &free),
        None
    );
    settings.set(HotkeyAction::ToggleMute, None);
    assert_eq!(
        holder_of(&settings, HotkeyAction::ToggleCamera, &mute),
        None
    );
    settings.set(HotkeyAction::PushToMute, Some(free.clone()));
    assert_eq!(
        holder_of(&settings, HotkeyAction::ToggleCamera, &free),
        Some(HotkeyAction::PushToMute)
    );
}

#[test]
fn the_key_that_starts_a_capture_is_no_answer_to_it() {
    for opener in [Key::Code(vk::ENTER), Key::Code(vk::SPACE)] {
        let mut capture = Capture::new();
        for down in [&[opener][..], &[opener], &[], &[opener]] {
            assert_eq!(capture.step(Modifiers::NONE, down), CaptureStep::Waiting);
        }
        // Pressed again, it is one.
        assert_eq!(
            capture.step(Modifiers::NONE, &[]),
            CaptureStep::Done(chord(Modifiers::NONE, &[opener]))
        );
    }
}

#[test]
fn a_capture_takes_the_largest_set_held_at_once() {
    let mut capture = Capture::new();
    assert_eq!(
        capture.step(Modifiers::NONE, &[]),
        CaptureStep::Waiting,
        "nothing pressed yet"
    );
    // The click on the page is not a key.
    assert_eq!(
        capture.step(Modifiers::NONE, &[Key::Mouse(1)]),
        CaptureStep::Waiting
    );
    assert_eq!(capture.step(Modifiers::NONE, &[]), CaptureStep::Waiting);
    // Ctrl, then G, then M with it, then G alone again, then nothing.
    assert_eq!(capture.step(Modifiers::CTRL, &[]), CaptureStep::Waiting);
    assert_eq!(capture.step(Modifiers::CTRL, &[G]), CaptureStep::Waiting);
    assert_eq!(capture.step(Modifiers::CTRL, &[G, M]), CaptureStep::Waiting);
    assert_eq!(capture.step(Modifiers::NONE, &[G]), CaptureStep::Waiting);
    assert_eq!(
        capture.step(Modifiers::NONE, &[]),
        CaptureStep::Done(chord(Modifiers::CTRL, &[G, M]))
    );
}

#[test]
fn escape_cancels_a_capture_and_a_chord_holds_at_most_four_keys() {
    let mut capture = Capture::new();
    capture.step(Modifiers::NONE, &[G]);
    assert_eq!(
        capture.step(Modifiers::NONE, &[G, Key::Code(vk::ESCAPE)]),
        CaptureStep::Cancelled
    );

    let mut capture = Capture::new();
    let many: Vec<Key> = (0x41..0x47).map(Key::Code).collect();
    capture.step(Modifiers::SHIFT, &many);
    let CaptureStep::Done(taken) = capture.step(Modifiers::NONE, &[]) else {
        panic!("a chord");
    };
    assert_eq!(taken.keys(), &many[..MAX_CHORD_KEYS]);
    assert_eq!(taken.modifiers(), Modifiers::SHIFT);
}

#[test]
fn a_reading_that_says_nothing_is_no_end_of_a_capture() {
    let mut capture = Capture::new();
    capture.step(Modifiers::CTRL, &[G]);
    capture.hear_nothing();
    // The keys are held still, and one more comes.
    assert_eq!(capture.step(Modifiers::CTRL, &[G, M]), CaptureStep::Waiting);
    capture.hear_nothing();
    assert_eq!(capture.step(Modifiers::CTRL, &[G, M]), CaptureStep::Waiting);
    assert_eq!(
        capture.step(Modifiers::NONE, &[]),
        CaptureStep::Done(chord(Modifiers::CTRL, &[G, M]))
    );
}

#[test]
fn a_chord_let_go_of_unseen_is_asked_for_again() {
    // What was down when the system speaks again: nothing, or a key that
    // is left of a larger chord.
    for left in [&[][..], &[M]] {
        let mut capture = Capture::new();
        capture.step(Modifiers::CTRL, &[G]);
        capture.hear_nothing();
        for down in [left, &[M], &[]] {
            let step = capture.step(Modifiers::NONE, down);
            assert_eq!(step, CaptureStep::Waiting, "{left:?}");
            if down.is_empty() {
                break;
            }
        }
        capture.step(Modifiers::CTRL, &[G, M]);
        assert_eq!(
            capture.step(Modifiers::NONE, &[]),
            CaptureStep::Done(chord(Modifiers::CTRL, &[G, M]))
        );
    }
    // The key the page was used with stays no answer.
    let mut capture = Capture::new();
    let opener = [Key::Code(vk::ENTER)];
    capture.step(Modifiers::NONE, &opener);
    capture.hear_nothing();
    for down in [&opener[..], &[]] {
        assert_eq!(capture.step(Modifiers::NONE, down), CaptureStep::Waiting);
    }
}

#[test]
fn a_side_button_alone_is_a_chord() {
    let mut capture = Capture::new();
    capture.step(Modifiers::NONE, &[Key::Mouse(4)]);
    assert_eq!(
        capture.step(Modifiers::NONE, &[]),
        CaptureStep::Done(chord(Modifiers::NONE, &[Key::Mouse(4)]))
    );
}

/// A service on keys the test presses; its signals come out of the
/// receiver.
fn service() -> (
    HotkeyService,
    crate::services::fake::FakeKeys,
    std::sync::mpsc::Receiver<HotkeySignal>,
) {
    let keys = crate::services::fake::FakeKeys::default();
    let (signals, received) = std::sync::mpsc::channel();
    let signals = Mutex::new(signals);
    let service = HotkeyService::start(
        Box::new(keys.clone()),
        Arc::new(move |signal| {
            let _ = signals
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .send(signal);
        }),
    )
    .expect("a thread");
    (service, keys, received)
}

const STEP: Duration = Duration::from_secs(10);

fn wait_until(what: &str, wanted: impl Fn() -> bool) {
    let deadline = Instant::now() + STEP;
    while !wanted() {
        assert!(Instant::now() < deadline, "it never happened: {what}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// Waits until the service has done a whole turn with the keys and the
/// orders as they are now. It may be in the middle of one: the next reading
/// can belong to that, the second not, and the third says that the turn of
/// the second is over.
fn seen(keys: &crate::services::fake::FakeKeys) {
    let before = keys.readings();
    wait_until("the keys are read", || keys.readings() >= before + 3);
}

#[test]
fn the_thread_sleeps_until_there_is_something_to_watch_for() {
    let (service, keys, received) = service();
    assert!(service.is_idle(), "nothing registered: asleep");
    // Keys that nobody watches for are not even read.
    keys.hold(Modifiers::NONE, &[M]);
    std::thread::sleep(POLL_INTERVAL * 4);
    assert!(service.is_idle());
    assert!(received.try_recv().is_err());
    keys.release();

    service.set_bindings(
        vec![Binding {
            action: HotkeyAction::ToggleMute,
            chord: chord(Modifiers::NONE, &[M]),
        }],
        Duration::ZERO,
    );
    wait_until("awake", || !service.is_idle());
    keys.hold(Modifiers::NONE, &[M]);
    assert_eq!(
        received.recv_timeout(STEP),
        Ok(HotkeySignal::Event(HotkeyEvent::Toggle(
            HotkeyAction::ToggleMute
        )))
    );
    keys.release();

    // Nothing to watch for again: back to sleep.
    service.set_bindings(Vec::new(), Duration::ZERO);
    wait_until("asleep again", || service.is_idle());
    service.stop();
}

#[test]
fn changing_the_shortcuts_or_stopping_releases_what_is_held() {
    let (service, keys, received) = service();
    let talk = Binding {
        action: HotkeyAction::PushToTalk,
        chord: chord(Modifiers::NONE, &[V]),
    };
    // A release delay far longer than the test: only a release on
    // purpose closes the microphone in time.
    service.set_bindings(vec![talk.clone()], Duration::from_secs(600));
    keys.hold(Modifiers::NONE, &[V]);
    assert_eq!(
        received.recv_timeout(STEP),
        Ok(HotkeySignal::Event(HotkeyEvent::Talking(true)))
    );
    // The same bindings again change nothing.
    service.set_bindings(vec![talk.clone()], Duration::from_secs(600));
    seen(&keys);
    assert!(received.try_recv().is_err());
    // Other bindings: the microphone closes, and opens again under
    // the new ones because the key is still down.
    service.set_bindings(vec![talk], Duration::from_secs(500));
    assert_eq!(
        received.recv_timeout(STEP),
        Ok(HotkeySignal::Event(HotkeyEvent::Talking(false)))
    );
    assert_eq!(
        received.recv_timeout(STEP),
        Ok(HotkeySignal::Event(HotkeyEvent::Talking(true)))
    );
    service.stop();
    assert_eq!(
        received.recv_timeout(STEP),
        Ok(HotkeySignal::Event(HotkeyEvent::Talking(false)))
    );
}

#[test]
fn a_capture_waits_while_the_system_is_silent() {
    let (service, keys, received) = service();
    service.capture(Some(HotkeyAction::ToggleMute));
    keys.hold(Modifiers::CTRL, &[G]);
    seen(&keys);
    keys.fall_silent(true);
    seen(&keys);
    assert!(received.try_recv().is_err(), "half a chord is no answer");
    keys.hold(Modifiers::CTRL, &[G, M]);
    keys.fall_silent(false);
    seen(&keys);
    keys.release();
    assert_eq!(
        received.recv_timeout(STEP),
        Ok(HotkeySignal::Captured(
            HotkeyAction::ToggleMute,
            chord(Modifiers::CTRL, &[G, M])
        ))
    );
    service.stop();
}

#[test]
fn a_silent_system_keeps_a_push_to_mute_through_changes_and_a_capture() {
    let (service, keys, received) = service();
    let of = |action, key| Binding {
        action,
        chord: chord(Modifiers::NONE, &[key]),
    };
    let mute = of(HotkeyAction::PushToMute, V);
    service.set_bindings(vec![mute.clone()], Duration::ZERO);
    keys.hold(Modifiers::NONE, &[V]);
    let muted = |down| Ok(HotkeySignal::Event(HotkeyEvent::PushToMute(down)));
    assert_eq!(received.recv_timeout(STEP), muted(true));

    keys.fall_silent(true);
    let more = vec![mute, of(HotkeyAction::ToggleCamera, G)];
    service.set_bindings(more, Duration::ZERO);
    seen(&keys);
    service.capture(Some(HotkeyAction::ToggleDeafen));
    seen(&keys);
    assert!(received.try_recv().is_err());

    // The system speaks again while the capture runs: the key is up.
    keys.release();
    keys.fall_silent(false);
    assert_eq!(received.recv_timeout(STEP), muted(false));
    service.stop();
    assert!(received.try_recv().is_err());
}

/// `action` on `key` alone.
fn on(action: HotkeyAction, key: Key) -> Binding {
    let chord = chord(Modifiers::NONE, &[key]);
    Binding { action, chord }
}

const MUTED: HotkeySignal = HotkeySignal::Event(HotkeyEvent::PushToMute(true));
const LIFTED: HotkeySignal = HotkeySignal::Event(HotkeyEvent::PushToMute(false));

#[test]
fn a_held_push_to_mute_outlasts_a_change_of_the_other_shortcuts() {
    let (service, keys, received) = service();
    let mute = on(HotkeyAction::PushToMute, V);
    service.set_bindings(vec![mute.clone()], Duration::ZERO);
    keys.hold(Modifiers::NONE, &[V]);
    assert_eq!(received.recv_timeout(STEP), Ok(MUTED));

    let camera = on(HotkeyAction::ToggleCamera, G);
    service.set_bindings(vec![camera, mute.clone()], Duration::ZERO);
    seen(&keys);
    service.set_bindings(vec![mute], Duration::from_millis(300));
    seen(&keys);
    assert_eq!(received.try_iter().collect::<Vec<_>>(), []);
    keys.release();
    assert_eq!(received.recv_timeout(STEP), Ok(LIFTED));

    keys.hold(Modifiers::NONE, &[V]);
    assert_eq!(received.recv_timeout(STEP), Ok(MUTED));
    // A whole turn, so that nothing but the stop ends it.
    seen(&keys);
    service.stop();
    assert_eq!(received.try_iter().collect::<Vec<_>>(), [LIFTED]);
}

#[test]
fn a_held_push_to_mute_outlasts_a_capture_and_ends_with_its_key_in_one() {
    let (service, keys, received) = service();
    service.set_bindings(vec![on(HotkeyAction::PushToMute, V)], Duration::ZERO);
    keys.hold(Modifiers::NONE, &[V]);
    assert_eq!(received.recv_timeout(STEP), Ok(MUTED));

    // One capture begins and ends while the key is down.
    for capture in [Some(HotkeyAction::ToggleDeafen), None] {
        service.capture(capture);
        seen(&keys);
        assert_eq!(received.try_iter().collect::<Vec<_>>(), [], "{capture:?}");
    }
    // In another one the key goes up, while G keeps that one waiting.
    service.capture(Some(HotkeyAction::ToggleDeafen));
    keys.hold(Modifiers::NONE, &[V, G]);
    seen(&keys);
    keys.hold(Modifiers::NONE, &[G]);
    assert_eq!(received.recv_timeout(STEP), Ok(LIFTED));
    service.capture(None);
    seen(&keys);
    service.stop();
    assert_eq!(received.try_iter().collect::<Vec<_>>(), []);
}

#[test]
fn a_stop_lifts_a_push_to_mute_that_nobody_followed() {
    for silent in [false, true] {
        let (service, keys, received) = service();
        service.set_bindings(vec![on(HotkeyAction::PushToMute, V)], Duration::ZERO);
        keys.hold(Modifiers::NONE, &[V]);
        assert_eq!(received.recv_timeout(STEP), Ok(MUTED));
        if silent {
            keys.fall_silent(true);
        } else {
            service.capture(Some(HotkeyAction::ToggleDeafen));
        }
        seen(&keys);
        service.stop();
        let ended: Vec<_> = received.try_iter().collect();
        assert_eq!(ended, [LIFTED], "silent: {silent}");
    }
}

#[test]
fn taking_the_last_shortcut_away_releases_what_is_held() {
    let (service, keys, received) = service();
    let talk = Binding {
        action: HotkeyAction::PushToTalk,
        chord: chord(Modifiers::NONE, &[V]),
    };
    // Far longer than the test, and the key stays down: only the lost
    // shortcut closes the microphone in time.
    let release_delay = Duration::from_secs(600);
    service.set_bindings(vec![talk], release_delay);
    keys.hold(Modifiers::NONE, &[V]);
    assert_eq!(
        received.recv_timeout(STEP),
        Ok(HotkeySignal::Event(HotkeyEvent::Talking(true)))
    );
    service.set_bindings(Vec::new(), release_delay);
    assert_eq!(
        received.recv_timeout(STEP),
        Ok(HotkeySignal::Event(HotkeyEvent::Talking(false)))
    );
    wait_until("asleep with the key still down", || service.is_idle());
    assert!(received.try_recv().is_err());
    service.stop();
}

#[test]
fn a_capture_holds_the_shortcuts_back_and_reports_the_chord_or_the_escape() {
    let (service, keys, received) = service();
    service.set_bindings(
        vec![Binding {
            action: HotkeyAction::ToggleMute,
            chord: chord(Modifiers::SHIFT, &[M]),
        }],
        Duration::ZERO,
    );
    service.capture(Some(HotkeyAction::ToggleDeafen));
    // The capture is under way once a reading has seen no key.
    seen(&keys);
    // Shift+M is a shortcut, but now it is the user's answer.
    keys.hold(Modifiers::SHIFT, &[M]);
    seen(&keys);
    assert!(received.try_recv().is_err(), "nothing fires, nothing yet");
    keys.release();
    assert_eq!(
        received.recv_timeout(STEP),
        Ok(HotkeySignal::Captured(
            HotkeyAction::ToggleDeafen,
            chord(Modifiers::SHIFT, &[M])
        ))
    );
    // The capture is over: the shortcut is one again.
    seen(&keys);
    keys.hold(Modifiers::SHIFT, &[M]);
    assert_eq!(
        received.recv_timeout(STEP),
        Ok(HotkeySignal::Event(HotkeyEvent::Toggle(
            HotkeyAction::ToggleMute
        )))
    );
    keys.release();
    seen(&keys);

    // Escape ends a capture without a chord.
    service.capture(Some(HotkeyAction::PushToTalk));
    seen(&keys);
    keys.hold(Modifiers::NONE, &[Key::Code(vk::ESCAPE)]);
    assert_eq!(
        received.recv_timeout(STEP),
        Ok(HotkeySignal::CaptureCancelled(HotkeyAction::PushToTalk))
    );
    keys.release();
    seen(&keys);

    // A capture that is called off reports nothing.
    service.capture(Some(HotkeyAction::PushToTalk));
    seen(&keys);
    service.capture(None);
    seen(&keys);
    keys.hold(Modifiers::NONE, &[G]);
    seen(&keys);
    keys.release();
    seen(&keys);
    assert!(received.try_recv().is_err());
    service.stop();
}
