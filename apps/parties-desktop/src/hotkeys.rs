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
//! - **What is held** outlasts a change of the other shortcuts, a capture and
//!   a system that does not say what is down. None of them opens a microphone:
//!   see `matcher`.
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
#[cfg(test)]
mod tests;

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

    /// Replaces the shortcuts that are watched for. What is held goes on if
    /// its shortcut is among the new ones; push to talk closes first.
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
                matcher.look_away(&mut events);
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
                matcher.lift_kept(keys, &mut events);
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
