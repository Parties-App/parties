//! The keys, read from an X server that is a thread of the test and says what
//! the test tells it to.

use std::io::{Read as _, Write as _};
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex, MutexGuard};

use parties_store::settings::{Chord, HotkeyAction};
use parties_ui::model::KeyName;
use x11rb::protocol::xinput::{
    DeviceType, ModifierInfo, XIDeviceInfo, XIQueryDeviceReply, XIQueryPointerReply,
    XIQueryVersionReply,
};
use x11rb::protocol::xproto::{
    MAPPING_NOTIFY_EVENT, QueryExtensionReply, QueryKeymapReply, QueryPointerReply, Setup,
};
use x11rb::rust_connection::DefaultStream;
use x11rb::x11_utils::Serialize;

use super::*;
use crate::hotkeys::{Binding, HotkeyEvent, Matcher, key_name};

/// How the server takes a question about the keys.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Mood {
    #[default]
    Answers,
    /// It takes the question, and says nothing until it answers again.
    Silent,
    Refuses,
    Leaves,
}

#[derive(Debug, Default)]
struct Machine {
    mood: Mood,
    /// Whether there is XInput 2.
    without_xinput: bool,
    /// The keys that are down, by the code of the server.
    keys: Vec<u8>,
    /// The buttons that are down, by the number of the server.
    buttons: Vec<u8>,
    /// The modifiers that are held, and those that are locked.
    held: u16,
    locked: u16,
    /// How many events it sends before each answer about the keys.
    events: usize,
    /// How often it was connected to.
    connections: u32,
    /// How many questions about the keys came, and how many have an answer.
    questions: u32,
    answered: u32,
}

const ROOT: Window = 0x111;
const POINTER: DeviceId = 7;
/// The number the server gives XInput.
const XINPUT_REQUESTS: u8 = 131;

#[derive(Clone, Default)]
struct FakeServer(Arc<Mutex<Machine>>);

impl FakeServer {
    fn machine(&self) -> MutexGuard<'_, Machine> {
        self.0.lock().expect("no test has failed")
    }

    fn keys(&self) -> SystemKeys {
        let server = self.clone();
        SystemKeys::over(KeyReader::Everywhere, Arc::new(move || server.connect()))
    }

    /// Answers again, first the question that was left open. That one is
    /// answered with the keys as they are now; the worker may not have the
    /// answer yet.
    fn answers_again(&self) {
        let left_open = |machine: &Machine| machine.questions - machine.answered;
        self.wait(|machine| left_open(machine) == 1);
        self.machine().mood = Mood::Answers;
        self.wait(|machine| left_open(machine) == 0);
    }

    fn wait(&self, wanted: impl Fn(&Machine) -> bool) {
        let since = Instant::now();
        while !wanted(&self.machine()) {
            assert!(since.elapsed() < PATIENCE, "{:?}", self.machine());
            std::thread::yield_now();
        }
    }

    fn connect(&self) -> Result<Server, String> {
        let (ours, theirs) = UnixStream::pair().map_err(|error| error.to_string())?;
        self.machine().connections += 1;
        let server = self.clone();
        std::thread::spawn(move || server.serve(theirs));
        let (stream, _) =
            DefaultStream::from_unix_stream(ours).map_err(|error| error.to_string())?;
        let setup = Setup {
            resource_id_mask: 0xFF,
            maximum_request_length: 0xFFFF,
            ..Setup::default()
        };
        let connection = RustConnection::for_connected_stream(stream, setup)
            .map_err(|error| error.to_string())?;
        Server::over(connection, ROOT).map_err(|error| error.to_string())
    }

    /// Answers until the other end is closed, or the server leaves.
    fn serve(&self, mut stream: UnixStream) {
        let mut sequence = 0_u16;
        let mut head = [0; 4];
        while stream.read_exact(&mut head).is_ok() {
            sequence += 1;
            let words = usize::from(u16::from_ne_bytes([head[2], head[3]]));
            let mut body = vec![0; words * 4 - 4];
            stream.read_exact(&mut body).expect("the whole request");
            let question = match head[0] {
                XINPUT_REQUESTS => (XINPUT_REQUESTS, head[1]),
                core => (core, 0),
            };
            let about_the_keys = question.0 == 44;
            if about_the_keys {
                self.machine().questions += 1;
            }
            while self.machine().mood == Mood::Silent {
                std::thread::sleep(Duration::from_millis(1));
            }
            let mood = self.machine().mood;
            let mut answer = match mood {
                Mood::Leaves => return,
                Mood::Refuses if about_the_keys => vec![0; 32],
                _ => self.answer(question),
            };
            answer.resize(answer.len().max(32), 0);
            answer[2..4].copy_from_slice(&sequence.to_ne_bytes());
            if answer[0] == 1 {
                let more = u32::try_from(answer.len() / 4 - 8).expect("a short answer");
                answer[4..8].copy_from_slice(&more.to_ne_bytes());
            }
            if about_the_keys {
                // The layout changed: every client is told, asked or not.
                let mut event = [0; 32];
                event[0] = MAPPING_NOTIFY_EVENT;
                event[2..4].copy_from_slice(&sequence.to_ne_bytes());
                let events = event.repeat(self.machine().events);
                if stream.write_all(&events).is_err() {
                    return;
                }
            }
            if stream.write_all(&answer).is_err() {
                return;
            }
            if about_the_keys {
                self.machine().answered += 1;
            }
        }
    }

    fn answer(&self, question: (u8, u8)) -> Vec<u8> {
        let machine = self.machine();
        let bits = |numbers: &[u8]| numbers.iter().fold(0_u32, |all, number| all | 1 << number);
        match question {
            (98, _) => QueryExtensionReply {
                sequence: 0,
                length: 0,
                present: !machine.without_xinput,
                major_opcode: XINPUT_REQUESTS,
                first_event: 0,
                first_error: 0,
            }
            .serialize()
            .to_vec(),
            (XINPUT_REQUESTS, 47) => XIQueryVersionReply {
                sequence: 0,
                length: 0,
                major_version: 2,
                minor_version: 2,
            }
            .serialize()
            .to_vec(),
            (XINPUT_REQUESTS, 48) => {
                let device = |deviceid, type_| XIDeviceInfo {
                    deviceid,
                    type_,
                    attachment: 0,
                    enabled: true,
                    name: Vec::new(),
                    classes: Vec::new(),
                };
                XIQueryDeviceReply {
                    sequence: 0,
                    length: 0,
                    infos: vec![
                        device(3, DeviceType::MASTER_KEYBOARD),
                        device(POINTER, DeviceType::MASTER_POINTER),
                    ],
                }
                .serialize()
            }
            (XINPUT_REQUESTS, 40) => XIQueryPointerReply {
                sequence: 0,
                length: 0,
                root: ROOT,
                child: 0,
                root_x: 0,
                root_y: 0,
                win_x: 0,
                win_y: 0,
                same_screen: true,
                mods: ModifierInfo {
                    base: machine.held.into(),
                    latched: 0,
                    locked: machine.locked.into(),
                    effective: (machine.held | machine.locked).into(),
                },
                group: xinput::GroupInfo {
                    base: 0,
                    latched: 0,
                    locked: 0,
                    effective: 0,
                },
                buttons: vec![bits(&machine.buttons)],
            }
            .serialize(),
            (44, _) => {
                let mut keys = [0; 32];
                for code in &machine.keys {
                    keys[usize::from(code / 8)] |= 1 << (code % 8);
                }
                QueryKeymapReply {
                    sequence: 0,
                    length: 0,
                    keys,
                }
                .serialize()
                .to_vec()
            }
            (38, _) => {
                let first_five = bits(&machine.buttons) >> 1 & 0b1_1111;
                let buttons = u16::try_from(first_five << 8).expect("a mask");
                QueryPointerReply {
                    same_screen: true,
                    sequence: 0,
                    length: 0,
                    root: ROOT,
                    child: 0,
                    root_x: 0,
                    root_y: 0,
                    win_x: 0,
                    win_y: 0,
                    mask: KeyButMask::from(buttons | machine.held),
                }
                .serialize()
                .to_vec()
            }
            other => panic!("nobody asks {other:?}"),
        }
    }
}

/// How long something may take that has to happen, however busy the computer.
const PATIENCE: Duration = Duration::from_secs(10);

/// Reads the keys until `done`, and gives `matcher` every reading. A busy
/// computer may be late with any answer, so one reading proves nothing about
/// the next.
fn read_until(
    matcher: &mut Matcher,
    keys: &mut SystemKeys,
    done: impl Fn(&SystemKeys) -> bool,
) -> Vec<HotkeyEvent> {
    let since = Instant::now();
    let mut events = Vec::new();
    loop {
        matcher.step(keys.read(), Instant::now(), &mut events);
        if done(keys) {
            return events;
        }
        assert!(since.elapsed() < PATIENCE, "it never came to that");
        std::thread::yield_now();
    }
}

/// What `matcher` makes of the keys up to the next answer, that one included.
fn step(matcher: &mut Matcher, keys: &mut SystemKeys) -> Vec<HotkeyEvent> {
    read_until(matcher, keys, |keys| keys.reading.is_some())
}

/// The same up to the end of the worker, with no answer on the way.
fn left_alone(matcher: &mut Matcher, keys: &mut SystemKeys) -> Vec<HotkeyEvent> {
    read_until(matcher, keys, |keys| {
        assert_eq!(keys.reading, None);
        keys.worker.is_none()
    })
}

/// What the next answer says is down.
fn answer(keys: &mut SystemKeys) -> (Modifiers, Vec<Key>) {
    step(&mut Matcher::new(Vec::new(), Duration::ZERO), keys);
    let state = keys.reading.expect("an answer");
    (state.modifiers(), state.all_down(8))
}

/// An answer that no key is down.
const NOTHING: (Modifiers, Vec<Key>) = (Modifiers::NONE, Vec::new());
const V: Key = Key::Code(0x56);
/// The key V, as the server numbers it.
const V_THERE: u8 = 55;

#[test]
fn every_key_is_listed_once_and_two_are_the_same_as_others() {
    let mut again = Vec::new();
    for (index, (code, key)) in KEYS.iter().enumerate() {
        assert!(*code >= 8, "{code} is no code of the server");
        assert!(KEYS[..index].iter().all(|(other, _)| other != code));
        if KEYS[..index].iter().any(|(_, other)| other == key) {
            again.push(*key);
        }
    }
    // Enter and = of the number pad.
    assert_eq!(again, [0x0D, 0xBB]);
}

#[test]
fn every_key_with_a_name_can_be_pressed() {
    let missing: Vec<u32> = (0..=0xFF)
        .filter(|code| key_name(Key::Code(*code)) != KeyName::Code(*code))
        .filter(|code| KEYS.iter().all(|(_, key)| key != code))
        .collect();
    assert_eq!(missing, Vec::<u32>::new(), "none is absent on Linux");
    let nameless: Vec<u32> = KEYS
        .iter()
        .map(|(_, key)| *key)
        .filter(|key| key_name(Key::Code(*key)) == KeyName::Code(*key))
        .collect();
    // The extra key of an ISO keyboard, and Menu.
    assert_eq!(nameless, [0xE2, 0x5D]);
    let mut buttons = BUTTONS.map(|(_, button)| button);
    buttons.sort_unstable();
    assert_eq!(buttons, [1, 2, 3, 4, 5]);
}

#[test]
fn keys_buttons_and_modifiers_are_read_at_one_moment() {
    let server = FakeServer::default();
    let mut keys = server.keys();
    assert_eq!(answer(&mut keys), NOTHING);
    {
        let mut machine = server.machine();
        machine.keys = vec![V_THERE, 36, 104];
        // The right one, the wheel and both at the side.
        machine.buttons = vec![3, 4, 5, 6, 7, 8, 9];
        machine.held = u16::from(KeyButMask::MOD4) | u16::from(KeyButMask::MOD1);
        // Shift Lock and Num Lock are on; nobody holds them.
        machine.locked = u16::from(KeyButMask::SHIFT) | u16::from(KeyButMask::MOD2);
    }
    let modifiers = Modifiers::ALT.with(Modifiers::META);
    let mut down = vec![Key::Mouse(2), Key::Mouse(4), Key::Mouse(5)];
    down.extend([Key::Code(0x0D), V]);
    assert_eq!(answer(&mut keys), (modifiers, down));
    let questions = server.machine().questions;
    let state = keys.reading.expect("an answer");
    assert!(state.is_down(V) && state.is_down(Key::Mouse(4)));
    assert!(!state.is_down(Key::Code(0x41)) && !state.is_down(Key::Mouse(1)));
    assert_eq!(state.all_down(2).len(), 2);
    // One question for each moment, however much is looked at in it.
    let machine = server.machine();
    assert_eq!((machine.connections, machine.questions), (1, questions));
}

#[test]
fn each_button_of_the_mouse_is_the_one_it_is_elsewhere() {
    let server = FakeServer::default();
    let mut keys = server.keys();
    // Left, middle, right, back and forward, in the numbers Windows has.
    for (there, here) in [(1, 1), (2, 3), (3, 2), (8, 4), (9, 5)] {
        server.machine().buttons = vec![there];
        let down = vec![Key::Mouse(here)];
        assert_eq!(answer(&mut keys), (Modifiers::NONE, down), "{there}");
    }
}

#[test]
fn without_xinput_only_the_side_buttons_are_missing() {
    let server = FakeServer::default();
    {
        let mut machine = server.machine();
        machine.without_xinput = true;
        machine.keys = vec![V_THERE];
        machine.buttons = vec![1, 2, 3, 4, 8, 9];
        machine.held = u16::from(KeyButMask::CONTROL) | u16::from(KeyButMask::SHIFT);
    }
    let mut down = vec![Key::Mouse(1), Key::Mouse(3), Key::Mouse(2)];
    down.push(V);
    let modifiers = Modifiers::CTRL.with(Modifiers::SHIFT);
    assert_eq!(answer(&mut server.keys()), (modifiers, down));
}

/// `action` on V, with no delay after push to talk.
fn on_v(action: HotkeyAction) -> Matcher {
    let chord = Chord::new(Modifiers::NONE, &[V]).expect("a chord");
    Matcher::new(vec![Binding { action, chord }], Duration::ZERO)
}

/// Push to talk on V, held down on `server`.
fn talking(server: &FakeServer, keys: &mut SystemKeys) -> Matcher {
    let mut matcher = on_v(HotkeyAction::PushToTalk);
    server.machine().keys = vec![V_THERE];
    assert_eq!(step(&mut matcher, keys), [HotkeyEvent::Talking(true)]);
    matcher
}

#[test]
fn a_server_that_fails_ends_push_to_talk_and_is_left_alone_for_a_while() {
    for mood in [Mood::Leaves, Mood::Refuses] {
        let server = FakeServer::default();
        let mut keys = server.keys();
        let mut matcher = talking(&server, &mut keys);
        server.machine().mood = mood;
        assert_eq!(
            left_alone(&mut matcher, &mut keys),
            [HotkeyEvent::Talking(false)],
            "{mood:?}"
        );
        server.machine().mood = Mood::Answers;
        // A loop that asked at once would get through again.
        for _ in 0..100 {
            assert!(keys.read().is_none(), "{mood:?}");
        }
        assert_eq!(server.machine().connections, 1, "{mood:?}");

        // Later it is asked again, and the key still is down.
        keys.rests_until = Some(Instant::now());
        assert_eq!(step(&mut matcher, &mut keys), [HotkeyEvent::Talking(true)]);
        assert_eq!(server.machine().connections, 2, "{mood:?}");
    }
}

#[test]
fn a_silent_server_holds_nobody_up() {
    let server = FakeServer::default();
    let mut keys = server.keys();
    let mut matcher = talking(&server, &mut keys);
    server.machine().mood = Mood::Silent;
    let since = Instant::now();
    let mut events = Vec::new();
    matcher.step(keys.read(), Instant::now(), &mut events);
    assert_eq!(events, [HotkeyEvent::Talking(false)]);
    // It is waited for once: a hundred times more would be 25 seconds.
    for _ in 0..100 {
        assert!(keys.read().is_none());
    }
    assert!(since.elapsed() < PATIENCE, "{:?}", since.elapsed());

    // The late answer, that V is down, is about a moment that has passed.
    server.answers_again();
    server.machine().keys.clear();
    assert_eq!(answer(&mut keys), NOTHING);
    assert_eq!(server.machine().connections, 1);
}

#[test]
fn a_question_that_is_open_is_not_asked_again() {
    let (questions, asked) = channel();
    let (answers, answered) = channel();
    let mut worker = Worker {
        questions,
        answers: answered,
        owes: false,
    };
    for _ in 0..100 {
        assert!(matches!(worker.ask(), Answer::Late));
    }
    assert_eq!(asked.try_iter().count(), 1);

    // Its answer is thrown away, and the next one is to a new question.
    let of = |buttons| Reading {
        keys: [0; 32],
        buttons,
        modifiers: Modifiers::NONE,
    };
    for buttons in [1, 2] {
        answers.send(Ok(of(buttons))).expect("a worker");
    }
    let Answer::Now(reading) = worker.ask() else {
        panic!("the second answer is there");
    };
    assert_eq!(reading, of(2));
    assert_eq!(asked.try_iter().count(), 1);
}

#[test]
fn a_server_that_is_not_there_is_no_key() {
    let mut keys = SystemKeys::over(
        KeyReader::InFrontForGood,
        Arc::new(|| Err("nobody".to_owned())),
    );
    assert_eq!(keys.reader(), KeyReader::InFrontForGood);
    let mut matcher = on_v(HotkeyAction::PushToTalk);
    assert_eq!(left_alone(&mut matcher, &mut keys), []);
    assert!(keys.told);
}

/// What `action` does while V is held across an answer that comes late.
fn held_across_a_late_answer(action: HotkeyAction) -> Vec<HotkeyEvent> {
    let server = FakeServer::default();
    let mut keys = server.keys();
    let mut matcher = on_v(action);
    server.machine().keys = vec![V_THERE];
    let mut seen = step(&mut matcher, &mut keys);
    server.machine().mood = Mood::Silent;
    matcher.step(keys.read(), Instant::now(), &mut seen);
    assert_eq!(keys.reading, None);
    server.answers_again();
    seen.extend(step(&mut matcher, &mut keys));
    server.machine().keys.clear();
    seen.extend(step(&mut matcher, &mut keys));
    seen
}

#[test]
fn one_press_across_a_late_answer_is_one_press() {
    let mute = HotkeyAction::ToggleMute;
    assert_eq!(held_across_a_late_answer(mute), [HotkeyEvent::Toggle(mute)]);
    assert_eq!(
        held_across_a_late_answer(HotkeyAction::PushToMute),
        [true, false].map(HotkeyEvent::PushToMute),
        "lifted when the key is up, and not before"
    );
}

#[test]
fn a_server_that_is_gone_lifts_no_push_to_mute() {
    let server = FakeServer::default();
    let mut keys = server.keys();
    let mut matcher = on_v(HotkeyAction::PushToMute);
    server.machine().keys = vec![V_THERE];
    assert_eq!(
        step(&mut matcher, &mut keys),
        [HotkeyEvent::PushToMute(true)]
    );
    server.machine().mood = Mood::Leaves;
    for _ in 0..4 {
        // After the first time another worker finds it as it is.
        keys.rests_until = None;
        assert_eq!(left_alone(&mut matcher, &mut keys), []);
    }
    assert_eq!(server.machine().connections, 4);
}

#[test]
fn the_events_of_the_server_do_not_gather() {
    let fake = FakeServer::default();
    fake.machine().events = 50;
    let server = fake.connect().expect("a connection");
    for _ in 0..2 {
        server.read().expect("a reading");
        let left = server.connection.poll_for_event().expect("a connection");
        assert!(left.is_none(), "{left:?}");
    }
}
