//! What the volume of the watched stream does on the phone, on the stage and
//! where the stream fills the phone: what it sets, and how long it is open.

mod common;

use common::{
    SCREEN,
    looks::{has_icon, ink, safe_area},
    phone::{Phone, SIZE},
    room::{self, PARTS, SARA, crowd, fill, parts, tap, watched},
    volume::{
        BEFORE, BESIDE, BUTTON, MUTE, OPEN, SLIDER, VALUE, both, filled_part, fills, finger,
        is_folded, on_stage, open, slide, tokens, view, volumes,
    },
};
use lurq::app::events::{NavigationCommand, TouchPhase};
use parties_ui::{
    Command,
    components::icon::Icon,
    model::{ShellState, StreamName, StreamSource, StreamView, Watching},
};

// --- What it sets ---

#[test]
fn a_finger_sets_the_volume_and_each_step_is_heard_at_once() {
    for (mut phone, _) in both(&watched(), SIZE) {
        open(&mut phone);
        let at = phone.bounds(SLIDER);
        finger(&mut phone, TouchPhase::Start, at, 0.5);
        // It takes the knob from where that is, and brings it nowhere.
        assert_eq!(view(&phone).volume, BEFORE);
        let mut steps = Vec::new();
        for step in 0..=20_u8 {
            let share = 0.5 + f32::from(step) / 100.0;
            finger(&mut phone, TouchPhase::Move, at, share);
            steps.push(view(&phone).volume);
            let said = format!("{}%", view(&phone).volume);
            assert_eq!(phone.window.text(VALUE), said);
        }
        finger(&mut phone, TouchPhase::End, at, 0.7);
        assert!(steps.is_sorted(), "{steps:?}");
        steps.insert(0, BEFORE);
        steps.dedup();
        assert!(steps.len() > 15, "{steps:?}");
        assert_eq!(volumes(&mut phone, SCREEN), steps[1..], "each is said once");
        assert!((105..=125).contains(&view(&phone).volume), "{steps:?}");
        // All the way there is no more than the most.
        slide(&mut phone, 0.1, 1.5);
        assert_eq!(view(&phone).volume, StreamView::VOLUME_MAX);
        let said = volumes(&mut phone, SCREEN);
        assert_eq!(said.last(), Some(&StreamView::VOLUME_MAX));
    }
}

#[test]
fn the_volume_moves_under_the_finger_while_the_core_is_slow() {
    for (mut phone, _) in both(&watched(), SIZE) {
        open(&mut phone);
        phone.slow_core();
        slide(&mut phone, 0.3, 0.6);
        let louder = view(&phone).volume;
        assert!(louder > BEFORE + 10, "{louder}");
        assert_eq!(phone.window.text(VALUE), format!("{louder}%"));
        assert_eq!(volumes(&mut phone, SCREEN).last(), Some(&louder));
        // The answers come, and it stays where the finger left it.
        while phone.answer_at_once(1) > 0 {}
        assert_eq!(view(&phone).volume, louder);
    }
}

#[test]
fn each_stream_has_a_volume_of_its_own() {
    let mut phone = on_stage(watched(), SIZE);
    open(&mut phone);
    slide(&mut phone, 0.3, 0.6);
    let louder = view(&phone).volume;
    phone.sent();
    phone.press("phone-still-3-screen");
    let hers = (SARA, StreamSource::Screen);
    assert_eq!(phone.sent(), [Command::WatchStream(hers.0, hers.1)]);
    assert_eq!(view(&phone).name(), hers);
    assert!(view(&phone).volume < louder, "{louder}");
    open(&mut phone);
    slide(&mut phone, 0.3, 0.8);
    let now = view(&phone).volume;
    assert_eq!(volumes(&mut phone, hers).last(), Some(&now));
    phone.window.click(MUTE);
    assert_eq!(phone.sent(), [Command::SetStreamMuted(hers, true)]);
}

#[test]
fn the_stream_is_muted_and_keeps_its_volume() {
    for (mut phone, _) in both(&watched(), SIZE) {
        let tokens = tokens(&phone);
        open(&mut phone);
        phone.window.click(MUTE);
        phone.advance(300);
        assert_eq!(phone.sent(), [Command::SetStreamMuted(SCREEN, true)]);
        assert!(has_icon(&mut phone, MUTE, Icon::SpeakerOff, tokens.text));
        assert_eq!(phone.window.text(VALUE), "70%");
        assert_eq!(ink(&mut phone, VALUE), [tokens.text_muted]);
        assert_eq!(filled_part(&mut phone), tokens.text_muted);
        // It says how loud the stream is once it is heard again.
        slide(&mut phone, 0.3, 0.6);
        let louder = view(&phone).volume;
        assert!(view(&phone).muted && louder > 100);
        assert_eq!(volumes(&mut phone, SCREEN).last(), Some(&louder));
        phone.advance(3100);
        phone.advance(400);
        assert!(has_icon(&mut phone, BUTTON, Icon::SpeakerOff, tokens.text));
        open(&mut phone);
        phone.window.click(MUTE);
        assert_eq!(phone.sent(), [Command::SetStreamMuted(SCREEN, false)]);
    }
}

#[test]
fn a_second_tap_on_the_button_changes_nothing() {
    for (mut phone, _) in both(&watched(), SIZE) {
        let (x, y, width, height) = phone.bounds(BUTTON);
        let middle = (x + width / 2.0, y + height / 2.0);
        for _ in 0..2 {
            phone.touch(middle);
            phone.advance(100);
        }
        assert!(phone.exists(OPEN));
        assert_eq!((view(&phone).volume, view(&phone).muted), (BEFORE, false));
        assert_eq!(phone.sent(), []);
    }
}

// --- How long it is open ---

#[test]
fn it_folds_up_three_seconds_after_the_last_touch_and_not_under_a_finger() {
    for (mut phone, is_filled) in both(&watched(), SIZE) {
        open(&mut phone);
        phone.advance(2500);
        assert!(phone.exists(OPEN));
        phone.window.click(MUTE);
        phone.advance(2500);
        assert!(
            phone.exists(OPEN),
            "a press on the speaker begins them anew"
        );

        let at = phone.bounds(SLIDER);
        finger(&mut phone, TouchPhase::Start, at, 0.5);
        for _ in 0..4 {
            phone.advance(3000);
            assert!(phone.exists(OPEN), "a finger rests on it");
        }
        finger(&mut phone, TouchPhase::End, at, 0.5);
        phone.advance(2900);
        assert!(phone.exists(OPEN));
        phone.advance(200);
        assert!(is_folded(&mut phone));
        if is_filled {
            // The other parts begin their own time then.
            phone.advance(2500);
            assert_eq!(parts(&mut phone), PARTS);
            phone.advance(1000);
            phone.advance(1000);
            assert_eq!(parts(&mut phone), [""; 0]);
            assert!(!phone.exists(BUTTON), "it goes with them");
        }
    }
}

#[test]
fn a_tap_beside_it_folds_it_up_and_does_nothing_else() {
    for (mut phone, is_filled) in both(&watched(), SIZE) {
        open(&mut phone);
        tap(&mut phone, BESIDE);
        assert!(is_folded(&mut phone));
        assert_eq!(phone.sent(), []);
        assert!(fills(&phone) == is_filled);
        if is_filled {
            assert_eq!(parts(&mut phone), PARTS);
            tap(&mut phone, BESIDE);
            phone.advance(1000);
            assert_eq!(
                parts(&mut phone),
                [""; 0],
                "the next one clears the picture"
            );
        }
    }
}

#[test]
fn it_goes_with_what_it_belongs_to() {
    type Change = fn(&mut ShellState);
    let changes: [(&str, bool, Change); 4] = [
        ("the sound is gone", false, |state| {
            room::view(state).has_sound = false;
        }),
        ("another stream", true, |state| {
            room::view(state).owner = SARA;
            let hers: StreamName = (SARA, StreamSource::Screen);
            let screen = &mut state.watching.full_screen;
            *screen = screen.map(|_| hers);
        }),
        ("no stream", false, |state| {
            state.watching = Watching::default();
        }),
        ("filled or shrunk", true, |state| {
            let screen = &mut state.watching.full_screen;
            *screen = screen.is_none().then_some(SCREEN);
        }),
    ];
    for (what, keeps_button, change) in changes {
        for (mut phone, _) in both(&watched(), SIZE) {
            open(&mut phone);
            let at = phone.bounds(SLIDER);
            finger(&mut phone, TouchPhase::Start, at, 0.5);
            finger(&mut phone, TouchPhase::Move, at, 0.6);
            let louder = view(&phone).volume;
            assert!(louder > BEFORE + 10, "{louder}");
            assert_eq!(volumes(&mut phone, SCREEN).last(), Some(&louder));
            phone.begin(change);
            assert!(!phone.exists(OPEN), "{what}");
            let has_button = phone.exists(BUTTON);
            assert_eq!(has_button, keeps_button, "{what}");
            // The finger is still on it, and sets nothing any more: not
            // that of the next stream either, nor once it is open again.
            for step in 0..20_u8 {
                let share = if step % 2 == 0 { 0.9 } else { 0.8 };
                finger(&mut phone, TouchPhase::Move, at, share);
                phone.advance(20);
                if step == 10 && has_button {
                    phone.window.click(BUTTON);
                    phone.advance(20);
                    assert!(phone.exists(OPEN), "{what}: it is open again");
                }
            }
            finger(&mut phone, TouchPhase::End, at, 0.9);
            assert_eq!(phone.sent(), [], "{what}");
            if let Some(view) = phone.window.model.stream_of_phone() {
                assert_eq!(view.volume, louder, "{what}");
            }
        }
    }
}

#[test]
fn it_folds_up_with_the_page_of_the_room() {
    let mut phone = on_stage(watched(), SIZE);
    open(&mut phone);
    phone.window.click("phone-tab-you");
    phone.advance(300);
    phone.window.click("phone-tab-room");
    phone.advance(300);
    assert!(is_folded(&mut phone));
}

#[test]
fn a_finger_on_it_moves_neither_the_picture_nor_the_page() {
    let mut phone = fill(watched(), SIZE);
    open(&mut phone);
    let (x, y, width, height) = phone.bounds(SLIDER);
    let from = (x + width / 2.0, y + height / 2.0);
    phone.swipe(from, (from.0, from.1 + 300.0));
    assert!(fills(&phone));
    assert_eq!(phone.sent(), []);

    let mut state = watched();
    crowd(&mut state, 30);
    let mut phone = on_stage(state, SIZE);
    let before = phone.bounds("phone-stage");
    open(&mut phone);
    let (x, y, width, height) = phone.bounds(SLIDER);
    let from = (x + width / 2.0, y + height / 2.0);
    phone.swipe(from, (from.0, from.1 - 100.0));
    assert_eq!(phone.bounds("phone-stage"), before);
    // The same finger beside it moves the page.
    phone.swipe((from.0, 600.0), (from.0, 500.0));
    assert!(phone.bounds("phone-stage").1 < before.1 - 50.0);
}

/// Turned sideways, the stream comes over any page of the tab.
#[test]
fn it_opens_on_a_stream_that_came_over_the_members() {
    let mut phone = on_stage(watched(), SIZE);
    phone.press("phone-open-members");
    assert!(!phone.exists("phone-stage"));
    phone.window.tree.resize(844, 390);
    phone.safe_area(safe_area((844, 390)));
    assert!(fills(&phone));
    phone.sent();
    tap(&mut phone, BESIDE);
    open(&mut phone);
    slide(&mut phone, 0.4, 0.6);
    assert!(view(&phone).volume > BEFORE + 10);
    phone.sent();
    phone.window.click(MUTE);
    phone.advance(300);
    assert_eq!(phone.sent(), [Command::SetStreamMuted(SCREEN, true)]);
    assert!(phone.exists(OPEN));
    // "Back" folds it up here too, and the stream stays.
    phone.window.tree.run_navigation(NavigationCommand::Back);
    phone.advance(300);
    assert!(is_folded(&mut phone) && fills(&phone));
}

// --- Where there is none ---

#[test]
fn a_stream_without_sound_has_no_volume() {
    let mut silent = watched();
    room::view(&mut silent).has_sound = false;
    for (mut phone, is_filled) in both(&silent, SIZE) {
        assert!(!phone.exists(BUTTON), "filled: {is_filled}");
        phone.begin(|state| room::view(state).has_sound = true);
        phone.advance(500);
        assert!(phone.exists(BUTTON), "it comes when the party tells of it");
    }
    let mut phone = on_stage(watched(), SIZE);
    phone.change(|state| state.watching = Watching::default());
    assert!(!phone.exists(BUTTON), "nothing is watched");
}

// --- Without a finger ---

#[test]
fn the_keyboard_opens_it_moves_it_and_keeps_it() {
    for (mut phone, _) in both(&watched(), SIZE) {
        focus(&mut phone, BUTTON);
        phone.window.key("Enter");
        phone.window.pass();
        assert_eq!(phone.window.focused().as_deref(), Some(SLIDER));
        phone.window.key("ArrowRight");
        assert_eq!(view(&phone).volume, BEFORE + 1);
        assert_eq!(volumes(&mut phone, SCREEN), [BEFORE + 1]);
        phone.advance(4000);
        phone.advance(4000);
        assert!(phone.exists(OPEN), "the keyboard is in it");
        phone.window.keys("Tab", true);
        assert_eq!(phone.window.focused().as_deref(), Some(MUTE));
        phone.window.key("Enter");
        assert_eq!(phone.sent(), [Command::SetStreamMuted(SCREEN, true)]);
        phone.advance(4000);
        assert!(phone.exists(OPEN));
        phone.window.key("Tab");
        phone.window.key("Tab");
        assert!(
            phone
                .window
                .focused()
                .is_some_and(|id| id != SLIDER && id != MUTE)
        );
        phone.advance(3100);
        phone.advance(300);
        assert!(!phone.exists(OPEN), "it left");
    }
}

#[test]
fn escape_and_the_way_back_fold_it_up_before_the_stream_goes() {
    for by_key in [true, false] {
        for (mut phone, is_filled) in both(&watched(), SIZE) {
            focus(&mut phone, BUTTON);
            phone.window.key("Enter");
            phone.window.pass();
            let back = |phone: &mut Phone| {
                if by_key {
                    phone.window.key("Escape");
                } else {
                    phone.window.tree.run_navigation(NavigationCommand::Back);
                }
                phone.window.pass();
                phone.advance(300);
            };
            back(&mut phone);
            assert!(is_folded(&mut phone));
            assert_eq!(phone.window.focused().as_deref(), Some(BUTTON));
            assert_eq!(phone.sent(), []);
            assert_eq!(fills(&phone), is_filled);
            back(&mut phone);
            let next = if is_filled {
                Command::SetStreamFullscreen(None)
            } else {
                Command::CloseStream
            };
            assert_eq!(phone.sent(), [next], "by key: {by_key}");
        }
    }
}

#[test]
fn back_folds_up_what_a_finger_opened_too() {
    let mut phone = on_stage(watched(), SIZE);
    open(&mut phone);
    assert!(phone.back());
    assert!(is_folded(&mut phone));
    assert_eq!((phone.window.focused(), phone.sent()), (None, Vec::new()));
}

/// Goes to `id` with the Tab key.
fn focus(phone: &mut Phone, id: &str) {
    for _ in 0..20 {
        if phone.window.focused().as_deref() == Some(id) {
            return;
        }
        phone.window.key("Tab");
    }
    panic!("Tab does not come to {id}");
}

/// lurq keeps the names only for the tools of a test build.
#[cfg(feature = "mcp")]
#[test]
fn it_is_said_to_who_does_not_see_it() {
    let said = |phone: &mut Phone, id: &str, what: &str| {
        let element = phone.window.tree.get_element_by_id_mut(id).expect(id);
        element.description(what).unwrap_or_default().to_owned()
    };
    for (mut phone, _) in both(&watched(), SIZE) {
        let name = said(&mut phone, BUTTON, "a11y_name");
        assert_eq!(name, "Volume of the stream");
        assert_eq!(said(&mut phone, BUTTON, "a11y_expanded"), "false");
        open(&mut phone);
        assert_eq!(said(&mut phone, SLIDER, "a11y_name"), name);
        assert_eq!(said(&mut phone, MUTE, "a11y_role"), "switch");
        assert_eq!(said(&mut phone, MUTE, "a11y_name"), "Mute the stream");
        assert_eq!(said(&mut phone, MUTE, "a11y_checked"), "false");
        phone.window.click(MUTE);
        assert_eq!(said(&mut phone, MUTE, "a11y_checked"), "true");
    }
}
