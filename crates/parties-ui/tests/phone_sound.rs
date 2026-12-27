//! Where a phone hears the voice room: what "Sound" says of it, and the sheet
//! that a finger resting on it opens.

mod common;

use common::{
    looks::{SIZES, cut, has_icon, ids, ink, look, restless, safe_area, texts},
    phone::{Phone, SIZE},
    room::{PARTS, fill, lose, parts, quiet, watched},
};
use lurq::app::{
    events::{MouseButton, TouchPhase},
    window::SafeAreaInsets,
};
use parties_ui::{
    Command, ShellModel,
    components::icon::Icon,
    model::{GoingInto, ShellState, SoundWay, SoundWayKind, VoiceBlockMenu},
    theme::Tokens,
};

const SHEET: &str = "phone-sound-ways";
const ROW: &str = "phone-sound-way-";
const SOUND: &str = "phone-sound";
const OVER: &str = "phone-stream-sound";
const LONG: &str = "The headphones of somebody who gives everything they own a very long name";

fn way(device: &str, kind: SoundWayKind, name: Option<&str>) -> SoundWay {
    SoundWay {
        device: device.to_owned(),
        kind,
        name: name.map(str::to_owned),
        used: false,
    }
}

/// The phone's own two, heard at the ear.
fn own() -> Vec<SoundWay> {
    let ear = way("ear", SoundWayKind::Ear, None);
    vec![
        SoundWay { used: true, ..ear },
        way("speaker", SoundWayKind::Speaker, None),
    ]
}

fn beans() -> SoundWay {
    way("beans", SoundWayKind::Bluetooth, Some("Beans"))
}

/// The phone's own two and four that are connected.
fn six() -> Vec<SoundWay> {
    let mut ways = own();
    ways.extend([
        beans(),
        way("cable", SoundWayKind::Cable, None),
        way("long", SoundWayKind::Bluetooth, Some(LONG)),
        way("other", SoundWayKind::Other, None),
    ]);
    ways
}

fn used(ways: &mut [SoundWay], device: &str) {
    for way in ways {
        way.used = way.device == device;
    }
}

fn with(mut state: ShellState, ways: Vec<SoundWay>) -> ShellState {
    state.me.sound_ways = ways;
    state
}

fn at(state: ShellState, size: (u32, u32), safe: SafeAreaInsets) -> Phone {
    let mut phone = Phone::sized(state, size, safe);
    phone.press("phone-tab-room");
    phone.sent();
    phone
}

/// The room, with these ways to hear it.
fn room(ways: Vec<SoundWay>) -> Phone {
    at(with(quiet(), ways), SIZE, safe_area(SIZE))
}

/// The same with the sheet up.
fn sheet(ways: Vec<SoundWay>) -> Phone {
    let mut phone = room(ways);
    phone.long_press(SOUND);
    assert!(phone.exists(SHEET));
    assert_eq!(phone.sent(), [Command::OpenSoundMenu]);
    phone
}

fn is_open(model: &ShellModel) -> bool {
    model.snapshot().open_menu == Some(VoiceBlockMenu::Sound)
}

/// The words of each row, from the top down, and whether it has the mark.
fn rows(phone: &mut Phone) -> Vec<(String, bool)> {
    let accent = Tokens::for_light(phone.window.model.light()).accent;
    let mut rows = Vec::new();
    for id in ids(phone, ROW) {
        let words = texts(phone, &id).concat();
        rows.push((words, has_icon(phone, &id, Icon::Check, accent)));
    }
    rows
}

fn row(words: &str, is_used: bool) -> (String, bool) {
    (words.to_owned(), is_used)
}

/// How much of the sheet is seen: it reaches past the lower edge.
fn height(phone: &mut Phone, window: (u32, u32)) -> f32 {
    window.1 as f32 - phone.in_sheet("sheet").1
}

/// Gives the keyboard to `id`.
fn focus(phone: &mut Phone, id: &str) {
    let tree = &mut phone.window.tree;
    tree.get_element_by_id_mut(id).expect(id).focus();
    phone.window.pass();
}

// --- What the sheet shows ---

#[test]
fn the_sheet_lists_the_ways_and_marks_the_one_in_use() {
    let mut phone = sheet(own());
    assert_eq!(
        rows(&mut phone),
        [row("Phone", true), row("Speaker", false)]
    );
    assert_eq!(phone.window.text("phone-sound-title"), "Sound");
    assert!(!phone.exists("phone-sound-off"));
    let tokens = Tokens::for_light(phone.window.model.light());
    for (id, icon) in [
        ("phone-sound-way-0", Icon::Ear),
        ("phone-sound-way-1", Icon::Speaker),
    ] {
        assert!(has_icon(&mut phone, id, icon, tokens.text_secondary));
        assert_eq!(ink(&mut phone, id), [tokens.text]);
    }

    // What is connected comes as it is, by its own name or by ours.
    let mut ways = six();
    used(&mut ways, "beans");
    phone.change(|state| state.me.sound_ways = ways);
    assert_eq!(
        rows(&mut phone),
        [
            row("Phone", false),
            row("Speaker", false),
            row("Beans", true),
            row("Headphones", false),
            row(LONG, false),
            row("Another device", false),
        ]
    );
    let secondary = tokens.text_secondary;
    assert!(has_icon(
        &mut phone,
        "phone-sound-way-2",
        Icon::Headphones,
        secondary
    ));
    // While nobody knows where the sound goes no row is marked.
    phone.change(|state| used(&mut state.me.sound_ways, ""));
    assert!(rows(&mut phone).iter().all(|(_, marked)| !marked));
}

#[test]
fn the_sheet_has_the_height_of_its_rows() {
    let mut phone = sheet(own());
    assert_eq!(height(&mut phone, SIZE), 207.0);
    assert_eq!(phone.bounds("phone-sound-way-0").3, 52.0);
    phone.change(|state| state.me.sound_ways.push(beans()));
    assert_eq!(height(&mut phone, SIZE), 260.0);
    phone.change(|state| {
        state.me.sound_ways.pop();
        state.me.deafened = true;
    });
    let with_line = height(&mut phone, SIZE);
    assert!((with_line - 233.0).abs() <= 1.0, "{with_line}");

    let none = SafeAreaInsets::default();
    let mut phone = at(with(quiet(), six()), (360, 640), none);
    phone.long_press(SOUND);
    assert_eq!(height(&mut phone, (360, 640)), 401.0);
    for id in ids(&phone, ROW) {
        let (_, y, _, row) = phone.in_sheet(&id);
        assert!(y + row <= 640.0, "{id}");
    }
}

#[test]
fn a_low_window_scrolls_the_ways_and_opens_at_the_one_in_use() {
    let none = SafeAreaInsets::default();
    let mut ways = six();
    used(&mut ways, "other");
    let mut phone = at(with(quiet(), ways), (640, 360), none);
    phone.long_press(SOUND);
    let (x, _, width, _) = phone.bounds("sheet");
    assert_eq!((x, width), (40.0, 560.0));
    assert_eq!(height(&mut phone, (640, 360)), 352.0);
    let is_seen = |phone: &mut Phone, id: &str| {
        let (_, y, _, height) = phone.in_sheet(id);
        y >= 8.0 && y + height <= 360.0
    };
    assert!(is_seen(&mut phone, "phone-sound-way-5"));
    assert!(!is_seen(&mut phone, "phone-sound-title"));
    phone.scroll((320.0, 200.0), -400.0);
    assert!(is_seen(&mut phone, "phone-sound-title"));

    let mut phone = at(with(quiet(), six()), (640, 360), none);
    phone.long_press(SOUND);
    assert!(is_seen(&mut phone, "phone-sound-title"));
    assert!(is_seen(&mut phone, "phone-sound-way-0"));
}

#[test]
fn it_fits_every_window_and_only_a_name_of_a_device_is_cut() {
    for size in SIZES {
        let mut state = with(quiet(), six());
        state.me.deafened = true;
        let mut phone = at(state, size, safe_area(size));
        phone.long_press(SOUND);
        assert!(phone.exists(SHEET), "{size:?}");
        let what = format!("{size:?}");
        look(&mut phone, &what, true);
        phone.wider_texts();
        look(&mut phone, &format!("{what}, wider"), true);
        for text in cut(&phone) {
            assert_eq!(text, LONG, "{what}");
        }
        assert_eq!(restless(&mut phone), 0, "{what}");
    }
}

// --- Choosing ---

#[test]
fn a_choice_goes_out_closes_the_sheet_and_the_button_follows() {
    let mut phone = sheet(own());
    phone.tap_in_sheet("phone-sound-way-1");
    assert_eq!(
        phone.sent(),
        [
            Command::CloseMenus,
            Command::HearRoomOn("speaker".to_owned())
        ]
    );
    assert!(!phone.exists(SHEET));
    let text = Tokens::for_light(phone.window.model.light()).text;
    assert!(has_icon(&mut phone, SOUND, Icon::Speaker, text));
    phone.long_press(SOUND);
    assert_eq!(
        rows(&mut phone),
        [row("Phone", false), row("Speaker", true)]
    );
}

#[test]
fn a_finger_chooses_the_device_it_came_down_on() {
    let without = |gone: &str| {
        let mut ways = own();
        ways.push(beans());
        ways.retain(|way| way.device != gone);
        ways
    };
    // What there is before and after the finger came down, where it did, and
    // what it chooses.
    let cases = [
        ("beans leave", without(""), without("beans"), "ear", true),
        (
            "beans leave",
            without(""),
            without("beans"),
            "speaker",
            true,
        ),
        (
            "they are gone",
            without(""),
            without("beans"),
            "beans",
            false,
        ),
        ("the ear goes", without(""), without("ear"), "beans", true),
        ("beans come", without("beans"), without(""), "ear", true),
        ("beans come", without("beans"), without(""), "speaker", true),
        ("all come", without("beans"), six(), "ear", true),
    ];
    for (what, before, after, on, is_chosen) in cases {
        // A tap, and a finger that rested until the row showed its press.
        for rests in [false, true] {
            let mut phone = sheet(before.clone());
            let place = before.iter().position(|way| way.device == on);
            let row = format!("{ROW}{}", place.expect("it is listed"));
            let (x, y, width, height) = phone.in_sheet(&row);
            let (x, y) = (x + width / 2.0, y + height / 2.0);
            phone.window.tree.finger(1, TouchPhase::Start, x, y, None);
            if rests {
                phone.advance(200);
                let now = phone.now();
                phone.window.tree.finger_tick(now);
            }
            phone.change(|state| state.me.sound_ways.clone_from(&after));
            phone.window.tree.finger(1, TouchPhase::End, x, y, None);
            phone.settle();
            let mut chosen = phone.sent();
            chosen.retain(|sent| matches!(sent, Command::HearRoomOn(_)));
            let expected = is_chosen.then(|| Command::HearRoomOn(on.to_owned()));
            assert_eq!(chosen, Vec::from_iter(expected), "{what}, on {on}: {rests}");
            assert_eq!(phone.exists(SHEET), !is_chosen, "{what}, on {on}: {rests}");
        }
    }
}

#[test]
fn a_finger_beside_the_rows_chooses_nothing() {
    let mut phone = sheet(own());
    // Not even after one that came down on a row and dragged.
    let (x, y, width, height) = phone.in_sheet("phone-sound-way-0");
    let (x, y) = (x + width / 2.0, y + height / 2.0);
    phone.swipe((x, y), (x, y - 40.0));
    phone.tap_in_sheet("phone-sound-title");
    assert_eq!(phone.sent(), []);
    assert!(phone.exists(SHEET));
}

#[test]
fn off_stays_off_and_the_sheet_says_so() {
    let mut phone = sheet(own());
    phone.change(|state| state.me.deafened = true);
    assert_eq!(
        phone.window.text("phone-sound-off"),
        "Your sound is off. Choosing here does not turn it on."
    );
    phone.tap_in_sheet("phone-sound-way-1");
    assert!(phone.window.model.me().deafened);
    let danger = Tokens::for_light(phone.window.model.light()).danger_label;
    assert!(has_icon(&mut phone, SOUND, Icon::SpeakerOff, danger));
}

// --- The button ---

#[test]
fn the_button_has_the_icon_of_the_way_the_sound_really_goes() {
    let mut phone = room(own());
    let text = Tokens::for_light(phone.window.model.light()).text;
    for (device, icon) in [
        ("ear", Icon::Ear),
        ("speaker", Icon::Speaker),
        ("beans", Icon::Headphones),
        // Nobody knows.
        ("", Icon::Headphones),
    ] {
        phone.change(|state| {
            state.me.sound_ways = six();
            used(&mut state.me.sound_ways, device);
        });
        assert!(has_icon(&mut phone, SOUND, icon, text), "{device}");
        assert_eq!(texts(&phone, SOUND), ["Sound"]);
    }
}

#[test]
fn a_tap_still_turns_the_sound_off_and_on() {
    let mut phone = room(own());
    let (x, y, width, height) = phone.bounds(SOUND);
    phone.tap((x + width / 2.0, y + height / 2.0));
    assert_eq!(phone.sent(), [Command::ToggleDeafen]);
    assert!(!phone.exists(SHEET));
    // The long press works with the sound off, and lifting it presses
    // nothing.
    phone.long_press(SOUND);
    assert_eq!(phone.sent(), [Command::OpenSoundMenu]);
    assert!(phone.exists("phone-sound-off"));
}

#[test]
fn with_one_way_alone_a_long_press_is_a_tap() {
    let one = vec![way("speaker", SoundWayKind::Speaker, None)];
    for ways in [one, Vec::new()] {
        let mut phone = room(ways);
        phone.long_press(SOUND);
        assert_eq!(phone.sent(), [Command::ToggleDeafen]);
        assert!(!phone.exists(SHEET));
        focus(&mut phone, SOUND);
        phone.window.key("ContextMenu");
        assert_eq!(phone.sent(), []);
    }
}

#[test]
fn a_held_or_a_lost_button_opens_nothing() {
    let mut phone = room(own());
    phone.change(|state| state.me.server_deafened = true);
    phone.long_press(SOUND);
    assert_eq!(phone.sent(), []);
    phone.change(|state| state.me.server_deafened = false);
    lose(&mut phone);
    phone.sent();
    phone.long_press(SOUND);
    assert!(phone.sent().is_empty() && !phone.exists(SHEET));
}

#[test]
fn it_opens_on_the_way_into_a_room() {
    let mut state = with(quiet(), own());
    let room = state.me.room.take().expect("a room");
    state.me.going_into = Some(GoingInto::Room(room));
    let mut phone = at(state, SIZE, safe_area(SIZE));
    phone.long_press(SOUND);
    assert!(phone.exists(SHEET));
}

// --- How it goes ---

#[test]
fn it_goes_with_the_room_the_party_and_the_choice() {
    type Change = fn(&mut ShellState);
    let changes: [Change; 2] = [
        |state| state.me.room = None,
        |state| state.me.sound_ways.truncate(1),
    ];
    for change in changes {
        let mut phone = sheet(own());
        phone.change(change);
        assert!(!phone.exists(SHEET) && !is_open(&phone.window.model));
    }
    let mut phone = sheet(own());
    lose(&mut phone);
    assert!(!phone.exists(SHEET) && !is_open(&phone.window.model));

    // A moderator who turns the sound off leaves it up, with the line.
    let mut phone = sheet(own());
    phone.change(|state| state.me.server_deafened = true);
    assert!(phone.exists(SHEET) && phone.exists("phone-sound-off"));
}

#[test]
fn it_is_put_away_without_a_choice() {
    let ways: [fn(&mut Phone); 4] = [
        |phone| phone.tap((195.0, 200.0)),
        |phone| assert!(phone.back()),
        |phone| {
            phone.window.key("Escape");
            phone.settle();
        },
        |phone| {
            let (x, y, width, _) = phone.in_sheet("phone-sound-title");
            phone.swipe((x + width / 2.0, y), (x + width / 2.0, y + 400.0));
        },
    ];
    for (index, away) in ways.into_iter().enumerate() {
        let mut phone = sheet(own());
        away(&mut phone);
        assert!(!phone.exists(SHEET), "{index}");
        assert!(!is_open(&phone.window.model), "{index}");
        assert!(phone.exists("phone-controls"), "{index}");
        let sent = phone.sent();
        let chose = sent
            .iter()
            .any(|sent| matches!(sent, Command::HearRoomOn(_)));
        assert!(!chose, "{index}");
    }
}

// --- By keyboard and mouse ---

#[test]
fn the_keyboard_opens_it_at_the_way_in_use_and_comes_back() {
    let mut ways = six();
    used(&mut ways, "speaker");
    let mut phone = room(ways);
    focus(&mut phone, SOUND);
    phone.window.key("ContextMenu");
    phone.settle();
    assert_eq!(phone.sent(), [Command::OpenSoundMenu]);
    let focused = |phone: &Phone| phone.window.focused().unwrap_or_default();
    assert_eq!(focused(&phone), "phone-sound-way-1");
    phone.window.key("ArrowDown");
    assert_eq!(focused(&phone), "phone-sound-way-2");
    phone.window.key("ArrowUp");
    phone.window.key("ArrowUp");
    assert_eq!(focused(&phone), "phone-sound-way-0");
    phone.window.key("Escape");
    phone.settle();
    assert!(!phone.exists(SHEET));
    assert_eq!(focused(&phone), SOUND);

    phone.window.key("ContextMenu");
    phone.settle();
    phone.window.key("ArrowDown");
    phone.window.key("Enter");
    phone.settle();
    let chosen = Command::HearRoomOn("beans".to_owned());
    assert_eq!(phone.sent().pop(), Some(chosen));
    assert!(!phone.exists(SHEET));
}

#[test]
fn the_right_button_opens_it_too() {
    let mut phone = room(own());
    let (x, y, width, height) = phone.bounds(SOUND);
    let (x, y) = (x + width / 2.0, y + height / 2.0);
    let tree = &mut phone.window.tree;
    tree.mouse_move(x, y);
    tree.mouse_down(x, y, MouseButton::Right);
    tree.mouse_up(x, y, MouseButton::Right);
    phone.settle();
    assert!(phone.exists(SHEET));
}

// --- Over a stream that fills the phone ---

#[test]
fn over_a_filled_stream_the_parts_stay_while_it_is_up() {
    let mut phone = fill(with(watched(), own()), SIZE);
    let text = Tokens::for_light(phone.window.model.light()).text;
    assert!(has_icon(&mut phone, OVER, Icon::Ear, text));
    phone.long_press(OVER);
    assert!(phone.exists(SHEET));
    phone.advance(4000);
    phone.advance(1000);
    assert_eq!(parts(&mut phone), PARTS);
    let (x, y, width, height) = phone.in_sheet("phone-sound-way-1");
    phone.touch((x + width / 2.0, y + height / 2.0));
    phone.advance(400);
    assert!(!phone.exists(SHEET));
    assert!(has_icon(&mut phone, OVER, Icon::Speaker, text));
    phone.advance(2400);
    assert_eq!(parts(&mut phone), PARTS, "their time begins now");
    phone.advance(300);
    phone.advance(1000);
    assert_eq!(parts(&mut phone), [""; 0]);
    // The stream is still filled.
    assert!(phone.exists("phone-stream-ground"));
}

#[test]
fn back_over_a_filled_stream_leaves_one_layer() {
    let mut phone = fill(with(watched(), own()), SIZE);
    phone.long_press(OVER);
    assert!(phone.back());
    assert!(!phone.exists(SHEET) && phone.exists("phone-stream-ground"));
    assert!(phone.back());
    assert!(!phone.exists("phone-stream-ground"));
}

// --- For who does not see it ---

/// lurq keeps the names only for the tools of a test build.
#[cfg(feature = "mcp")]
#[test]
fn it_is_said_to_who_does_not_see_it() {
    let said = |phone: &mut Phone, id: &str, what: &str| {
        let element = phone.window.tree.get_element_by_id_mut(id).expect(id);
        element.description(what).unwrap_or_default().to_owned()
    };
    let mut phone = sheet(own());
    assert_eq!(said(&mut phone, SOUND, "a11y_name"), "Sound, Phone");
    assert_eq!(said(&mut phone, SOUND, "a11y_role"), "switch");
    assert_eq!(said(&mut phone, "phone-sound-way-0", "a11y_role"), "radio");
    assert_eq!(
        said(&mut phone, "phone-sound-way-0", "a11y_checked"),
        "true"
    );
    assert_eq!(
        said(&mut phone, "phone-sound-way-1", "a11y_checked"),
        "false"
    );
    let mut ways = own();
    ways.push(beans());
    used(&mut ways, "beans");
    let mut phone = fill(with(watched(), ways), SIZE);
    assert_eq!(said(&mut phone, OVER, "a11y_name"), "Sound, Beans");
}
