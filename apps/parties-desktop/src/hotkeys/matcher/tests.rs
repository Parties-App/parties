use std::collections::BTreeSet;

use parties_store::settings::{HotkeySettings, InputMode, Key};

use super::*;
use crate::hotkeys::registered;

/// Keys a test holds down.
#[derive(Default)]
struct Held {
    modifiers: Modifiers,
    keys: BTreeSet<u64>,
}

fn id(key: Key) -> u64 {
    match key {
        Key::Code(code) => u64::from(code),
        Key::Mouse(button) => (1 << 40) | u64::from(button),
    }
}

impl Held {
    fn of(modifiers: Modifiers, keys: &[Key]) -> Self {
        Self {
            modifiers,
            keys: keys.iter().copied().map(id).collect(),
        }
    }
}

impl KeyState for Held {
    fn modifiers(&self) -> Modifiers {
        self.modifiers
    }

    fn is_down(&self, key: Key) -> bool {
        self.keys.contains(&id(key))
    }

    fn all_down(&self, _limit: usize) -> Vec<Key> {
        Vec::new()
    }
}

const V: Key = Key::Code(0x56);
const G: Key = Key::Code(0x47);
const M: Key = Key::Code(0x4D);

fn chord(modifiers: Modifiers, keys: &[Key]) -> Chord {
    Chord::new(modifiers, keys).expect("a chord")
}

fn step(matcher: &mut Matcher, held: &Held, now: Instant) -> Vec<HotkeyEvent> {
    let mut events = Vec::new();
    matcher.step(Some(held), now, &mut events);
    events
}

/// A reading that says nothing.
fn silence(matcher: &mut Matcher, now: Instant) -> Vec<HotkeyEvent> {
    let mut events = Vec::new();
    matcher.step(None, now, &mut events);
    events
}

#[test]
fn push_to_talk_survives_modifiers_and_closes_after_the_delay() {
    let binding = Binding {
        action: HotkeyAction::PushToTalk,
        chord: chord(Modifiers::NONE, &[V]),
    };
    let mut matcher = Matcher::new(vec![binding], Duration::from_millis(200));
    let start = Instant::now();
    let at = |ms: u64| start + Duration::from_millis(ms);

    assert_eq!(step(&mut matcher, &Held::default(), at(0)), []);
    let talking = Held::of(Modifiers::NONE, &[V]);
    assert_eq!(
        step(&mut matcher, &talking, at(10)),
        [HotkeyEvent::Talking(true)]
    );
    // Sprinting: Shift goes down and up while talking.
    let sprinting = Held::of(Modifiers::SHIFT, &[V]);
    assert_eq!(step(&mut matcher, &sprinting, at(20)), []);
    assert_eq!(step(&mut matcher, &talking, at(30)), []);
    // The key goes up: the microphone stays open for the delay.
    assert_eq!(step(&mut matcher, &Held::default(), at(40)), []);
    assert_eq!(step(&mut matcher, &Held::default(), at(239)), []);
    assert_eq!(
        step(&mut matcher, &Held::default(), at(240)),
        [HotkeyEvent::Talking(false)]
    );
    assert_eq!(step(&mut matcher, &Held::default(), at(500)), []);
}

#[test]
fn pressing_again_within_the_delay_keeps_the_microphone_open() {
    let binding = Binding {
        action: HotkeyAction::PushToTalk,
        chord: chord(Modifiers::NONE, &[V]),
    };
    let mut matcher = Matcher::new(vec![binding], Duration::from_millis(200));
    let start = Instant::now();
    let at = |ms: u64| start + Duration::from_millis(ms);
    let down = Held::of(Modifiers::NONE, &[V]);
    assert_eq!(
        step(&mut matcher, &down, at(0)),
        [HotkeyEvent::Talking(true)]
    );
    assert_eq!(step(&mut matcher, &Held::default(), at(10)), []);
    assert_eq!(step(&mut matcher, &down, at(100)), []);
    // Long after the first release: still open, the key is down.
    assert_eq!(step(&mut matcher, &down, at(900)), []);
    assert_eq!(step(&mut matcher, &Held::default(), at(910)), []);
    assert_eq!(
        step(&mut matcher, &Held::default(), at(1110)),
        [HotkeyEvent::Talking(false)]
    );
}

#[test]
fn a_held_chord_needs_its_modifiers_to_engage_but_not_to_stay() {
    let binding = Binding {
        action: HotkeyAction::PushToTalk,
        chord: chord(Modifiers::CTRL, &[V]),
    };
    let mut matcher = Matcher::new(vec![binding], Duration::ZERO);
    let now = Instant::now();
    assert_eq!(
        step(&mut matcher, &Held::of(Modifiers::NONE, &[V]), now),
        []
    );
    assert_eq!(
        step(
            &mut matcher,
            &Held::of(Modifiers::CTRL.with(Modifiers::SHIFT), &[V]),
            now
        ),
        [HotkeyEvent::Talking(true)],
        "more modifiers than asked for are fine"
    );
    assert_eq!(
        step(&mut matcher, &Held::of(Modifiers::NONE, &[V]), now),
        [],
        "Ctrl went up: still talking"
    );
    assert_eq!(
        step(&mut matcher, &Held::default(), now),
        [HotkeyEvent::Talking(false)]
    );
}

#[test]
fn a_toggle_fires_once_on_the_exact_chord() {
    let bindings = vec![
        Binding {
            action: HotkeyAction::ToggleMute,
            chord: chord(Modifiers::NONE, &[M]),
        },
        Binding {
            action: HotkeyAction::ToggleDeafen,
            chord: chord(Modifiers::CTRL, &[M]),
        },
    ];
    let mut matcher = Matcher::new(bindings, Duration::ZERO);
    let now = Instant::now();
    // A capital M is not the plain M.
    assert_eq!(
        step(&mut matcher, &Held::of(Modifiers::SHIFT, &[M]), now),
        []
    );
    assert_eq!(step(&mut matcher, &Held::default(), now), []);
    let plain = Held::of(Modifiers::NONE, &[M]);
    assert_eq!(
        step(&mut matcher, &plain, now),
        [HotkeyEvent::Toggle(HotkeyAction::ToggleMute)]
    );
    assert_eq!(step(&mut matcher, &plain, now), [], "held: once");
    assert_eq!(step(&mut matcher, &Held::default(), now), []);
    assert_eq!(
        step(&mut matcher, &Held::of(Modifiers::CTRL, &[M]), now),
        [HotkeyEvent::Toggle(HotkeyAction::ToggleDeafen)]
    );
}

#[test]
fn push_to_mute_says_down_and_up() {
    let binding = Binding {
        action: HotkeyAction::PushToMute,
        chord: chord(Modifiers::NONE, &[G, V]),
    };
    let mut matcher = Matcher::new(vec![binding], Duration::ZERO);
    let now = Instant::now();
    assert_eq!(
        step(&mut matcher, &Held::of(Modifiers::NONE, &[G]), now),
        [],
        "half a chord is none"
    );
    assert_eq!(
        step(&mut matcher, &Held::of(Modifiers::NONE, &[G, V]), now),
        [HotkeyEvent::PushToMute(true)]
    );
    assert_eq!(
        step(&mut matcher, &Held::of(Modifiers::NONE, &[V]), now),
        [HotkeyEvent::PushToMute(false)]
    );
}

#[test]
fn releasing_closes_what_is_held() {
    let bindings = vec![
        Binding {
            action: HotkeyAction::PushToTalk,
            chord: chord(Modifiers::NONE, &[V]),
        },
        Binding {
            action: HotkeyAction::PushToMute,
            chord: chord(Modifiers::NONE, &[G]),
        },
    ];
    let mut matcher = Matcher::new(bindings, Duration::from_secs(1));
    let mut events = Vec::new();
    matcher.step(
        Some(&Held::of(Modifiers::NONE, &[V, G])),
        Instant::now(),
        &mut events,
    );
    events.clear();
    matcher.release(&mut events);
    assert_eq!(
        events,
        [HotkeyEvent::PushToMute(false), HotkeyEvent::Talking(false)]
    );
    events.clear();
    matcher.release(&mut events);
    assert!(events.is_empty(), "nothing is held any more");
}

/// A matcher of one shortcut, with no delay after push to talk.
fn one(action: HotkeyAction, modifiers: Modifiers, key: Key) -> Matcher {
    let chord = chord(modifiers, &[key]);
    Matcher::new(vec![Binding { action, chord }], Duration::ZERO)
}

const CTRL_SHIFT: Modifiers = Modifiers::CTRL.with(Modifiers::SHIFT);

#[test]
fn silence_closes_push_to_talk_and_it_opens_as_it_does_at_first() {
    let mut matcher = one(HotkeyAction::PushToTalk, Modifiers::CTRL, V);
    let now = Instant::now();
    let whole = Held::of(Modifiers::CTRL, &[V]);
    assert_eq!(
        step(&mut matcher, &whole, now),
        [HotkeyEvent::Talking(true)]
    );
    assert_eq!(silence(&mut matcher, now), [HotkeyEvent::Talking(false)]);
    assert_eq!(silence(&mut matcher, now), []);
    // The key alone kept it open; it does not open it.
    let key_alone = Held::of(Modifiers::NONE, &[V]);
    assert_eq!(step(&mut matcher, &key_alone, now), []);
    assert_eq!(
        step(&mut matcher, &whole, now),
        [HotkeyEvent::Talking(true)]
    );
}

#[test]
fn a_toggle_fires_once_for_a_hold_across_silence() {
    let mut matcher = one(HotkeyAction::ToggleMute, CTRL_SHIFT, M);
    let now = Instant::now();
    let fired = [HotkeyEvent::Toggle(HotkeyAction::ToggleMute)];
    let whole = Held::of(CTRL_SHIFT, &[M]);
    assert_eq!(step(&mut matcher, &whole, now), fired);
    assert_eq!(silence(&mut matcher, now), []);
    assert_eq!(step(&mut matcher, &whole, now), []);
    // The modifiers come and go; the key was never seen up.
    assert_eq!(
        step(&mut matcher, &Held::of(Modifiers::NONE, &[M]), now),
        []
    );
    assert_eq!(step(&mut matcher, &whole, now), []);
    assert_eq!(step(&mut matcher, &Held::of(CTRL_SHIFT, &[]), now), []);
    assert_eq!(step(&mut matcher, &whole, now), fired);
}

#[test]
fn a_toggle_pressed_in_silence_fires_when_it_is_seen() {
    let mut matcher = one(HotkeyAction::ToggleMute, Modifiers::NONE, M);
    let now = Instant::now();
    assert_eq!(step(&mut matcher, &Held::default(), now), []);
    assert_eq!(silence(&mut matcher, now), []);
    assert_eq!(
        step(&mut matcher, &Held::of(Modifiers::NONE, &[M]), now),
        [HotkeyEvent::Toggle(HotkeyAction::ToggleMute)]
    );
}

#[test]
fn push_to_mute_outlasts_silence_until_its_key_is_seen_up() {
    let mut matcher = one(HotkeyAction::PushToMute, Modifiers::CTRL, V);
    let now = Instant::now();
    assert_eq!(
        step(&mut matcher, &Held::of(Modifiers::CTRL, &[V]), now),
        [HotkeyEvent::PushToMute(true)]
    );
    for later in 0..100 {
        assert_eq!(silence(&mut matcher, now + Duration::from_secs(later)), []);
    }
    // Ctrl went up meanwhile, as it may without silence.
    assert_eq!(
        step(&mut matcher, &Held::of(Modifiers::NONE, &[V]), now),
        []
    );
    assert_eq!(silence(&mut matcher, now), []);
    assert_eq!(
        step(&mut matcher, &Held::default(), now),
        [HotkeyEvent::PushToMute(false)]
    );
}

#[test]
fn a_change_in_silence_ends_only_the_shortcut_it_takes_away() {
    let of = |action, key| Binding {
        action,
        chord: chord(Modifiers::NONE, &[key]),
    };
    let mute = of(HotkeyAction::PushToMute, V);
    let toggle = of(HotkeyAction::ToggleMute, M);
    let both = Held::of(Modifiers::NONE, &[V, M]);
    let now = Instant::now();
    let mut matcher = Matcher::new(vec![toggle.clone(), mute.clone()], Duration::ZERO);
    assert_eq!(step(&mut matcher, &both, now).len(), 2);
    silence(&mut matcher, now);

    // Another shortcut comes, a capture begins: neither knows of the keys.
    let mut events = Vec::new();
    let camera = of(HotkeyAction::ToggleCamera, G);
    matcher.watch(
        vec![mute, camera.clone(), toggle],
        Duration::ZERO,
        &mut events,
    );
    matcher.look_away(&mut events);
    assert_eq!(events, []);
    assert_eq!(step(&mut matcher, &both, now), []);

    // What takes the shortcut away ends it.
    silence(&mut matcher, now);
    matcher.watch(vec![camera], Duration::ZERO, &mut events);
    assert_eq!(events, [HotkeyEvent::PushToMute(false)]);
}

#[test]
fn a_reading_for_a_capture_lifts_what_was_let_go_of_in_silence() {
    let mut matcher = one(HotkeyAction::PushToMute, Modifiers::NONE, V);
    let held = Held::of(Modifiers::NONE, &[V]);
    let now = Instant::now();
    step(&mut matcher, &held, now);
    silence(&mut matcher, now);
    let mut events = Vec::new();
    matcher.lift_kept(&held, &mut events);
    assert_eq!(events, []);
    matcher.lift_kept(&Held::default(), &mut events);
    assert_eq!(events, [HotkeyEvent::PushToMute(false)]);
}

/// Push to mute on V, and the toggle of the mute on Ctrl+Shift+M.
fn mute_and_toggle() -> [Binding; 2] {
    [
        Binding {
            action: HotkeyAction::PushToMute,
            chord: chord(Modifiers::NONE, &[V]),
        },
        Binding {
            action: HotkeyAction::ToggleMute,
            chord: chord(CTRL_SHIFT, &[M]),
        },
    ]
}

/// What the shortcuts are changed to while the two are held.
fn other_shortcuts() -> Vec<(Vec<Binding>, Duration)> {
    let [mute, toggle] = mute_and_toggle();
    let camera = Binding {
        action: HotkeyAction::ToggleCamera,
        chord: chord(Modifiers::NONE, &[G]),
    };
    let both = vec![mute.clone(), toggle.clone()];
    vec![
        (vec![camera, toggle, mute], Duration::ZERO),
        (both.clone(), Duration::from_millis(300)),
        (both, Duration::ZERO),
    ]
}

#[test]
fn a_change_of_other_shortcuts_ends_and_repeats_nothing_that_is_held() {
    let now = Instant::now();
    let mut matcher = Matcher::new(mute_and_toggle().to_vec(), Duration::ZERO);
    let toggled = HotkeyEvent::Toggle(HotkeyAction::ToggleMute);
    let whole = Held::of(CTRL_SHIFT, &[V, M]);
    let mut events = step(&mut matcher, &whole, now);
    assert_eq!(events, [HotkeyEvent::PushToMute(true), toggled]);
    events.clear();
    for (bindings, release_delay) in other_shortcuts() {
        matcher.watch(bindings, release_delay, &mut events);
        // The modifiers may come and go; the keys are down.
        for modifiers in [CTRL_SHIFT, Modifiers::NONE, CTRL_SHIFT] {
            matcher.step(Some(&Held::of(modifiers, &[V, M])), now, &mut events);
        }
        assert_eq!(events, []);
    }
    assert_eq!(
        step(&mut matcher, &Held::default(), now),
        [HotkeyEvent::PushToMute(false)]
    );
    assert_eq!(
        step(&mut matcher, &whole, now),
        [HotkeyEvent::PushToMute(true), toggled]
    );
}

#[test]
fn a_key_that_goes_up_with_a_change_ends_its_mute_once() {
    let now = Instant::now();
    for (bindings, release_delay) in other_shortcuts() {
        let mut matcher = Matcher::new(mute_and_toggle().to_vec(), Duration::ZERO);
        step(&mut matcher, &Held::of(Modifiers::NONE, &[V]), now);
        let mut events = Vec::new();
        matcher.watch(bindings, release_delay, &mut events);
        for _ in 0..2 {
            matcher.step(Some(&Held::default()), now, &mut events);
        }
        assert_eq!(events, [HotkeyEvent::PushToMute(false)]);
    }
}

#[test]
fn a_capture_keeps_what_is_held_until_its_keys_are_seen_up() {
    let now = Instant::now();
    let whole = Held::of(CTRL_SHIFT, &[V, M]);
    let mut matcher = Matcher::new(mute_and_toggle().to_vec(), Duration::ZERO);
    assert_eq!(step(&mut matcher, &whole, now).len(), 2);

    // Down through the whole of a capture, and after it.
    let mut events = Vec::new();
    matcher.look_away(&mut events);
    matcher.lift_kept(&whole, &mut events);
    matcher.step(Some(&whole), now, &mut events);
    assert_eq!(events, []);

    // Let go of during the next one, one after the other.
    matcher.look_away(&mut events);
    matcher.lift_kept(&Held::of(CTRL_SHIFT, &[M]), &mut events);
    assert_eq!(events, [HotkeyEvent::PushToMute(false)]);
    events.clear();
    matcher.step(Some(&Held::of(CTRL_SHIFT, &[M])), now, &mut events);
    matcher.look_away(&mut events);
    matcher.lift_kept(&Held::default(), &mut events);
    assert_eq!(events, []);
    assert_eq!(
        step(&mut matcher, &whole, now),
        [
            HotkeyEvent::PushToMute(true),
            HotkeyEvent::Toggle(HotkeyAction::ToggleMute)
        ]
    );
}

#[test]
fn a_push_to_mute_ends_once_with_its_own_shortcut() {
    let mute = |key| {
        let mut settings = HotkeySettings::default();
        settings.set(
            HotkeyAction::PushToMute,
            Some(chord(Modifiers::NONE, &[key])),
        );
        settings
    };
    let now = Instant::now();
    let voice = InputMode::VoiceActivity;
    for (what, settings, mode) in [
        ("taken away", HotkeySettings::default(), voice),
        ("other keys", mute(G), voice),
        ("another input mode", mute(V), InputMode::PushToTalk),
    ] {
        for captures in [false, true] {
            let mut matcher = Matcher::new(registered(&mute(V), voice), Duration::ZERO);
            let held = Held::of(Modifiers::NONE, &[V]);
            step(&mut matcher, &held, now);
            let mut events = Vec::new();
            if captures {
                matcher.look_away(&mut events);
            }
            matcher.watch(registered(&settings, mode), Duration::ZERO, &mut events);
            // By the change itself: the system may say nothing after it.
            assert_eq!(events, [HotkeyEvent::PushToMute(false)], "{what}");
            matcher.step(Some(&held), now, &mut events);
            matcher.step(Some(&Held::default()), now, &mut events);
            assert_eq!(events, [HotkeyEvent::PushToMute(false)], "{what}");
        }
    }
}

#[test]
fn push_to_talk_closes_at_once_and_only_its_whole_chord_opens_it_again() {
    let talk = Binding {
        action: HotkeyAction::PushToTalk,
        chord: chord(Modifiers::CTRL, &[V]),
    };
    let delay = Duration::from_secs(1);
    let now = Instant::now();
    let whole = Held::of(Modifiers::CTRL, &[V]);
    let key_alone = Held::of(Modifiers::NONE, &[V]);
    // Down when the change or the capture comes, or let go of and still open
    // for the release delay.
    for last in [&key_alone, &Held::default()] {
        for captures in [false, true] {
            let mut matcher = Matcher::new(vec![talk.clone()], delay);
            assert_eq!(
                step(&mut matcher, &whole, now),
                [HotkeyEvent::Talking(true)]
            );
            assert_eq!(step(&mut matcher, last, now), []);
            let mut events = Vec::new();
            if captures {
                matcher.look_away(&mut events);
                matcher.lift_kept(last, &mut events);
            } else {
                matcher.watch(vec![talk.clone()], delay, &mut events);
            }
            matcher.step(Some(last), now, &mut events);
            matcher.step(Some(last), now + delay * 2, &mut events);
            assert_eq!(events, [HotkeyEvent::Talking(false)]);
            assert_eq!(
                step(&mut matcher, &whole, now),
                [HotkeyEvent::Talking(true)]
            );
        }
    }
}
