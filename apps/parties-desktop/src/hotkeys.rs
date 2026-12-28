//! Global shortcuts: push to talk and the others, while any program has
//! the focus.
//!
//! # How keys are read
//!
//! The state of the keys is *polled*, every [`POLL_INTERVAL`]. Polling is what
//! works while a full-screen game has the focus and what gives a key going up
//! as well as down, which push to talk needs; a registered system hotkey gives
//! neither a bare key nor its release. The operating system is behind
//! [`KeySource`]; everything else here is plain logic that takes the keys and
//! the time as arguments.
//!
//! # The rules
//!
//! - **Held actions** (push to talk, push to mute): the chord engages when
//!   its keys are down together with at least its modifiers, and once
//!   engaged it stays engaged until one of its keys is released. Games
//!   bind Shift, Ctrl and Alt to sprint, crouch and walk: pressing or
//!   releasing a modifier in mid-sentence never cuts the transmission.
//! - **Toggles** fire on the press of the exact chord: `M` does not toggle
//!   while a capital `M` is typed, and Ctrl+M does not fire a plain `M`.
//! - **Push to talk** stays open for the release delay of the settings
//!   after the key went up.
//! - **A system that does not say** what is down opens no microphone: see
//!   `matcher`.
//!
//! # Capturing a chord
//!
//! The Hotkeys page asks for the next keys the user presses. The largest set
//! of keys held at once is the chord, with the modifiers held at that moment,
//! and it is taken when every key is up again. Escape cancels. The left and
//! right mouse buttons are not taken: they are what the user clicks the page
//! with. A reading that says nothing is none: see [`Capture::hear_nothing`].
//!
//! A capture also ends without a chord when the window no longer shows it
//! (the page or the view changed), when the window loses the focus, and
//! after [`CAPTURE_TIMEOUT`] ([`capture_ends`]): keys pressed in another
//! program are not an answer to the page. A chord another action already
//! has is not taken from it: the page asks which of the two keeps it
//! ([`holder_of`]).
//!
//! What the codes of the keys are, and what the page calls them, is in
//! `names`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use parties_store::limits::MAX_CHORD_KEYS;
use parties_store::settings::{Chord, HotkeyAction, HotkeySettings, InputMode, Key, Modifiers};
use parties_ui::model::KeyReader;

mod matcher;
mod names;

pub use matcher::{HotkeyEvent, Matcher, hold_active, toggle_down};
pub use names::{key_name, shown};

/// How often the keys are read while a shortcut is registered or a chord is
/// being captured.
pub const POLL_INTERVAL: Duration = Duration::from_millis(8);

/// How long a capture waits for keys before it ends by itself.
pub const CAPTURE_TIMEOUT: Duration = Duration::from_secs(10);

/// How often the system is asked whether the keys may be read everywhere,
/// while they are read.
const LOOK_AT_PERMISSION: Duration = Duration::from_secs(1);

/// The most keys a capture looks at in one reading. More than a chord
/// holds, so that a hand on the keyboard does not hide the keys that
/// matter.
pub const MAX_KEYS_READ: usize = 8;

/// Virtual-key codes this module names.
pub mod vk {
    /// Escape: cancels a capture.
    pub const ESCAPE: u32 = 0x1B;
    /// Enter and Space: press the field that starts a capture.
    pub const ENTER: u32 = 0x0D;
    pub const SPACE: u32 = 0x20;
    /// F1; the function keys follow it.
    pub const F1: u32 = 0x70;
}

/// The keys and the buttons of the mouse at one moment.
pub trait KeyState {
    /// The modifier keys that are down.
    fn modifiers(&self) -> Modifiers;

    /// Whether a key or a mouse button is down.
    fn is_down(&self, key: Key) -> bool;

    /// Every key and mouse button that is down, modifiers left out, at
    /// most `limit` of them. Only a capture asks for it.
    fn all_down(&self, limit: usize) -> Vec<Key>;
}

/// The keys of the machine, as they are right now.
///
/// An implementation reads the system; the fake of the tests is a set the
/// test writes.
pub trait KeySource: Send {
    /// Where the keys are heard, which is known at the start: everywhere, but
    /// for what the user of a Mac did not allow
    /// ([`KeySource::read_everywhere`]), or in front only, for good.
    fn reader(&self) -> KeyReader {
        KeyReader::Everywhere
    }

    /// Takes a reading: what is down now, or `None` if the system does not
    /// say. That is not the same as nothing being down: a key that was held
    /// may be held still, and nobody knows.
    fn read(&mut self) -> Option<&dyn KeyState>;

    /// Whether the system lets the client read the keys while another
    /// program has the focus. Only macOS asks its user about that.
    fn read_everywhere(&mut self) -> bool {
        true
    }

    /// Asks the user to allow it, where they were not asked yet. With
    /// `insist` the user wants to allow it now, and one who refused before
    /// is shown where the system keeps the answer. Does not wait for them.
    fn ask_to_read_everywhere(&mut self, _insist: bool) {}
}

/// Whether a capture that runs must end without a chord: `elapsed` since
/// it started, whether the window is the one in front, and whether the
/// window still shows the capture.
#[must_use]
pub fn capture_ends(elapsed: Duration, window_in_front: bool, window_shows_it: bool) -> bool {
    elapsed >= CAPTURE_TIMEOUT || !window_in_front || !window_shows_it
}

/// The action other than `action` that has `chord` now, if one has.
#[must_use]
pub fn holder_of(
    settings: &HotkeySettings,
    action: HotkeyAction,
    chord: &Chord,
) -> Option<HotkeyAction> {
    HotkeyAction::ALL
        .iter()
        .copied()
        .filter(|other| *other != action)
        .find(|other| settings.chord(*other) == Some(chord))
}
/// A shortcut that is watched for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Binding {
    /// What it does.
    pub action: HotkeyAction,
    /// The keys.
    pub chord: Chord,
}

/// The shortcuts to watch for, given the settings and the input mode.
///
/// Push to talk is watched only while the input mode is push to talk, and
/// push to mute only while it is voice activity: the Hotkeys page says so
/// under each. Every other action that has a chord is watched.
#[must_use]
pub fn registered(settings: &HotkeySettings, input_mode: InputMode) -> Vec<Binding> {
    HotkeyAction::ALL
        .iter()
        .copied()
        .filter(|action| match action {
            HotkeyAction::PushToTalk => input_mode == InputMode::PushToTalk,
            HotkeyAction::PushToMute => input_mode == InputMode::VoiceActivity,
            _ => true,
        })
        .filter_map(|action| {
            let chord = settings.chord(action)?.clone();
            Some(Binding { action, chord })
        })
        .collect()
}

/// Whether an action is held (push to talk, push to mute) and not a
/// toggle.
#[must_use]
pub const fn is_held(action: HotkeyAction) -> bool {
    matches!(action, HotkeyAction::PushToTalk | HotkeyAction::PushToMute)
}

/// Where a capture stands after a reading of the keys.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CaptureStep {
    /// The user has not finished: keys are still down, or none was
    /// pressed yet.
    Waiting,
    /// Escape was pressed.
    Cancelled,
    /// Every key is up again: this is the chord.
    Done(Chord),
}

/// Takes the next chord the user presses.
#[derive(Clone, Debug, Default)]
pub struct Capture {
    /// The largest set of keys seen down at once.
    peak: Vec<Key>,
    /// The modifiers that were down with it.
    modifiers: Modifiers,
    /// A reading saw neither Enter nor Space: from then on they are keys
    /// like any other.
    opener_up: bool,
    /// The system has not said what is down since the last reading.
    unheard: bool,
    /// What was pressed is not known in full: it is no answer, and the next
    /// one begins when every key is up.
    starts_over: bool,
}

impl Capture {
    /// A capture that has seen nothing yet.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The system does not say what is down. The capture goes on where the
    /// next reading shows all of its keys down still. Where one went up
    /// meanwhile, others may have come and gone with it, so what was seen may
    /// be half a chord: the user presses the keys again.
    pub fn hear_nothing(&mut self) {
        self.unheard = true;
    }

    /// One reading: the modifiers that are down, and every other key and
    /// button that is.
    pub fn step(&mut self, modifiers: Modifiers, down: &[Key]) -> CaptureStep {
        if down.contains(&Key::Code(vk::ESCAPE)) {
            return CaptureStep::Cancelled;
        }
        if core::mem::take(&mut self.unheard) && !self.peak.iter().all(|key| down.contains(key)) {
            self.peak.clear();
            self.starts_over = true;
        }
        // The key the field was pressed with may still be down.
        let opens = |key: &Key| matches!(key, Key::Code(vk::ENTER | vk::SPACE));
        self.opener_up |= !down.iter().any(opens);
        let opener_up = self.opener_up;
        // The buttons the page is clicked with are not part of a chord.
        let mut keys: Vec<Key> = down
            .iter()
            .copied()
            .filter(|key| !matches!(key, Key::Mouse(1 | 2)))
            .filter(|key| opener_up || !opens(key))
            .collect();
        keys.dedup();
        keys.truncate(MAX_CHORD_KEYS);
        if self.starts_over {
            self.starts_over = !keys.is_empty();
            return CaptureStep::Waiting;
        }
        if keys.is_empty() {
            if self.peak.is_empty() {
                return CaptureStep::Waiting;
            }
            return match Chord::new(self.modifiers, &self.peak) {
                Some(chord) => CaptureStep::Done(chord),
                // Unreachable with what `keys` can hold; a chord that the
                // store would not take is not one.
                None => CaptureStep::Cancelled,
            };
        }
        if keys.len() > self.peak.len() {
            self.peak = keys;
            self.modifiers = modifiers;
        }
        CaptureStep::Waiting
    }
}

/// What the service tells whoever listens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HotkeySignal {
    /// A shortcut did something.
    Event(HotkeyEvent),
    /// The chord for an action was captured.
    Captured(HotkeyAction, Chord),
    /// The capture for an action was cancelled with Escape.
    CaptureCancelled(HotkeyAction),
    /// The shortcuts work only while the client is in front (`true`), or
    /// everywhere again: the user of a Mac decides it. Said when it
    /// changes, and everywhere is what holds until then.
    HeldBack(bool),
}

/// Where the signals of the service go. Called on the service's thread.
pub type HotkeySink = Arc<dyn Fn(HotkeySignal) + Send + Sync>;

/// What the service is asked to do; changed from outside, read by its
/// thread.
#[derive(Default)]
struct Wanted {
    bindings: Vec<Binding>,
    release_delay: Duration,
    /// Incremented when the bindings change: the thread makes a new
    /// matcher.
    generation: u64,
    capture: Option<HotkeyAction>,
    /// The user is to be asked for the keys of other programs; whether to
    /// insist.
    ask: Option<bool>,
    stop: bool,
}

struct Shared {
    wanted: Mutex<Wanted>,
    changed: Condvar,
    /// Whether the thread has anything to read keys for.
    idle: AtomicBool,
}

impl Shared {
    fn wanted(&self) -> MutexGuard<'_, Wanted> {
        self.wanted.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The thread that reads the keys.
///
/// It sleeps while there is nothing to watch for: no shortcut registered
/// and no capture under way. Otherwise it reads the keys every
/// [`POLL_INTERVAL`].
pub struct HotkeyService {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl core::fmt::Debug for HotkeyService {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("HotkeyService").finish_non_exhaustive()
    }
}

impl HotkeyService {
    /// Starts the thread on `keys`. Nothing is watched for until
    /// [`HotkeyService::set_bindings`] says what.
    ///
    /// # Errors
    ///
    /// What the system reports when the thread cannot be started.
    pub fn start(keys: Box<dyn KeySource>, sink: HotkeySink) -> std::io::Result<Self> {
        let shared = Arc::new(Shared {
            wanted: Mutex::new(Wanted::default()),
            changed: Condvar::new(),
            idle: AtomicBool::new(true),
        });
        let thread = std::thread::Builder::new()
            .name("parties-hotkeys".to_owned())
            .spawn({
                let shared = Arc::clone(&shared);
                move || run(&shared, keys, &sink)
            })?;
        Ok(Self {
            shared,
            thread: Some(thread),
        })
    }

    /// Replaces the shortcuts that are watched for. What was held is
    /// released first.
    pub fn set_bindings(&self, bindings: Vec<Binding>, release_delay: Duration) {
        let mut wanted = self.shared.wanted();
        if wanted.bindings != bindings || wanted.release_delay != release_delay {
            wanted.bindings = bindings;
            wanted.release_delay = release_delay;
            wanted.generation += 1;
            self.shared.changed.notify_all();
        }
    }

    /// Starts capturing the chord for an action, or stops (`None`). While
    /// a capture runs no shortcut fires: the keys are the user's answer.
    pub fn capture(&self, action: Option<HotkeyAction>) {
        let mut wanted = self.shared.wanted();
        if wanted.capture != action {
            wanted.capture = action;
            self.shared.changed.notify_all();
        }
    }

    /// Has the user asked whether the keys may be read while another
    /// program has the focus ([`KeySource::ask_to_read_everywhere`]).
    pub fn ask_to_read_everywhere(&self, insist: bool) {
        let mut wanted = self.shared.wanted();
        wanted.ask = Some(insist || wanted.ask.unwrap_or(false));
        self.shared.changed.notify_all();
    }

    /// Whether the thread is asleep: nothing registered, nothing captured.
    #[must_use]
    pub fn is_idle(&self) -> bool {
        self.shared.idle.load(Ordering::Acquire)
    }

    /// Stops the thread and waits for it. What was held is released.
    pub fn stop(mut self) {
        self.end();
    }

    fn end(&mut self) {
        self.shared.wanted().stop = true;
        self.shared.changed.notify_all();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for HotkeyService {
    fn drop(&mut self) {
        self.end();
    }
}

/// The thread of the service.
fn run(shared: &Shared, mut keys: Box<dyn KeySource>, sink: &HotkeySink) {
    let mut matcher = Matcher::new(Vec::new(), Duration::ZERO);
    let mut generation = 0;
    let mut capturing: Option<(HotkeyAction, Capture)> = None;
    let mut events = Vec::new();
    let mut held_back = false;
    let mut look_at: Option<Instant> = None;
    loop {
        // What is wanted now. The lock is not held while keys are read or
        // the sink is called.
        let (wanted_capture, new_bindings, ask) = {
            let mut wanted = shared.wanted();
            loop {
                if wanted.stop {
                    drop(wanted);
                    matcher.release(&mut events);
                    for event in events.drain(..) {
                        sink(HotkeySignal::Event(event));
                    }
                    return;
                }
                let nothing_to_do = wanted.bindings.is_empty()
                    && wanted.capture.is_none()
                    && wanted.ask.is_none()
                    && wanted.generation == generation
                    && capturing.is_none();
                if !nothing_to_do {
                    break;
                }
                shared.idle.store(true, Ordering::Release);
                wanted = shared
                    .changed
                    .wait(wanted)
                    .unwrap_or_else(PoisonError::into_inner);
            }
            shared.idle.store(false, Ordering::Release);
            let new_bindings = (wanted.generation != generation).then(|| {
                generation = wanted.generation;
                (wanted.bindings.clone(), wanted.release_delay)
            });
            (wanted.capture, new_bindings, wanted.ask.take())
        };

        if let Some(insist) = ask {
            keys.ask_to_read_everywhere(insist);
        }
        if look_at.is_none_or(|at| Instant::now() >= at) {
            look_at = Some(Instant::now() + LOOK_AT_PERMISSION);
            let now_held_back = !keys.read_everywhere();
            if held_back != now_held_back {
                held_back = now_held_back;
                sink(HotkeySignal::HeldBack(held_back));
            }
        }

        // Before anything ends what is held: that is not for a change to do
        // while nobody knows whether the key is down.
        let read = keys.read();
        if read.is_none() {
            matcher.hear_nothing(Instant::now());
        }
        if let Some((bindings, release_delay)) = new_bindings {
            matcher.watch(bindings, release_delay, &mut events);
        }
        match (wanted_capture, &capturing) {
            (Some(action), None) => {
                // The keys now belong to the capture.
                matcher.release(&mut events);
                capturing = Some((action, Capture::new()));
            }
            (Some(action), Some((current, _))) if action != *current => {
                capturing = Some((action, Capture::new()));
            }
            (None, Some(_)) => capturing = None,
            _ => {}
        }

        if let Some((action, capture)) = &mut capturing {
            let step = if let Some(keys) = read {
                matcher.lift_unheard(keys, &mut events);
                capture.step(keys.modifiers(), &keys.all_down(MAX_KEYS_READ))
            } else {
                capture.hear_nothing();
                CaptureStep::Waiting
            };
            let signal = match step {
                CaptureStep::Waiting => None,
                CaptureStep::Cancelled => Some(HotkeySignal::CaptureCancelled(*action)),
                CaptureStep::Done(chord) => Some(HotkeySignal::Captured(*action, chord)),
            };
            if let Some(signal) = signal {
                capturing = None;
                // Only if it is still the capture that was asked for: one
                // that was replaced meanwhile starts over at the next turn.
                let mut wanted = shared.wanted();
                if wanted.capture == wanted_capture {
                    wanted.capture = None;
                }
                drop(wanted);
                sink(signal);
            }
        } else {
            matcher.step(read, Instant::now(), &mut events);
        }
        for event in events.drain(..) {
            sink(HotkeySignal::Event(event));
        }

        // Sleeps one interval, or less when something changes.
        let wanted = shared.wanted();
        let _ = shared
            .changed
            .wait_timeout(wanted, POLL_INTERVAL)
            .unwrap_or_else(PoisonError::into_inner);
    }
}

#[cfg(test)]
mod tests {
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
}
