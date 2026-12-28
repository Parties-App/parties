//! What the buttons ask for, with the mouse and with the keyboard.

use lurq::app::events::MouseButton;
use parties_ui::{
    Command,
    model::{KeyTouch, TouchPhase},
};

use crate::setting::{ASKED, Asked, FAILED, LATER, LINK, REMOVE, ROW, keys_page, party};

const KEY: u32 = 3;

#[test]
fn link_key_asks_once_and_cancel_takes_everything_back() {
    for state in ["one", "failed"] {
        let mut window = Asked::on(party(state));
        let before = window.card();
        let words = window.word(LINK);
        window.shell.click(LINK);
        assert_eq!(window.sent(), [Command::LinkKey(KEY)]);
        assert_eq!(window.word(LINK), words, "the word stays");
        assert_eq!(window.word(LATER), "Cancel");
        window.shell.click(LINK);
        assert_eq!(window.sent(), [], "it is off");
        // Another button was pressed: "Cancel" is on at once.
        window.shell.click(LATER);
        assert_eq!(window.sent(), [Command::KeyDialogCancel]);
        assert_eq!(window.card(), before, "{state}");
        assert!(window.shell.model.snapshot().toasts.is_empty());
    }
}

#[test]
fn two_presses_on_cancel_do_not_put_the_card_off() {
    let mut window = Asked::on(party("windows"));
    window.shell.click(LATER);
    window.shell.click(LATER);
    assert_eq!(window.sent(), [Command::KeyDialogCancel]);
    assert_eq!(window.word(LATER), "Later");
    window.rest();
    window.shell.click(LATER);
    assert_eq!(window.sent(), [Command::PutOffKeyLink]);
    assert!(!window.shell.exists("key-request"));
}

#[test]
fn two_presses_in_the_row_ask_once_and_do_not_cancel() {
    for state in ["one", "failed"] {
        let mut window = Asked::on(keys_page(state));
        let (before, words) = (window.row(), window.word(ROW));
        window.shell.click(ROW);
        window.shell.click(ROW);
        assert_eq!(window.sent(), [Command::LinkKey(KEY)], "{state}");
        assert_eq!(window.word(ROW), "Cancel");
        window.shell.click(REMOVE);
        assert_eq!(window.sent(), [], "Remove is off while the key is asked");
        window.rest();
        window.shell.click(ROW);
        window.shell.click(ROW);
        assert_eq!(window.sent(), [Command::KeyDialogCancel], "{state}");
        assert_eq!((window.row(), window.word(ROW)), (before, words));
        window.shell.click(REMOVE);
        assert_eq!(window.sent(), [Command::RemoveKey(KEY)]);
    }
}

/// The keyboard stays on the button it pressed, which waits.
#[test]
fn enter_twice_asks_once_and_shift_tab_goes_to_cancel() {
    let mut window = Asked::on(party("one"));
    window.tab_to(LINK);
    window.shell.key("Enter");
    window.shell.key("Enter");
    window.shell.key(" ");
    assert_eq!(window.sent(), [Command::LinkKey(KEY)]);
    assert_eq!(window.shell.focused().as_deref(), Some(LINK));
    window.shell.key("Escape");
    assert_eq!(window.sent(), [], "it is no layer");
    window.shell.keys("Tab", true);
    assert_eq!(window.shell.focused().as_deref(), Some(LATER));
    window.shell.key("Enter");
    assert_eq!(window.sent(), [Command::KeyDialogCancel]);
    // A second one would be "Later".
    window.shell.key("Enter");
    assert_eq!(window.sent(), []);
    assert_eq!(window.shell.focused().as_deref(), Some(LATER));
}

/// After a failed try the keyboard is still on the button, which is on again.
#[test]
fn the_keyboard_can_try_again() {
    let mut window = Asked::on(party("one"));
    window.tab_to(LINK);
    window.shell.key("Enter");
    window.touch(FAILED);
    assert_eq!(window.word(LINK), "Try again");
    assert_eq!(window.shell.focused().as_deref(), Some(LINK));
    window.sent();
    window.shell.key("Enter");
    assert_eq!(window.sent(), [Command::LinkKey(KEY)]);
}

/// The system repeats a key that is held. It presses once until it is let go,
/// however long that is and whatever the button says by then.
#[test]
fn a_key_that_is_held_presses_once() {
    for (state, button) in [(keys_page("one"), ROW), (party("one"), LINK)] {
        let mut window = Asked::on(state);
        window.tab_to(button);
        let hold = |window: &mut Asked| {
            let (enter, code) = ("Enter".to_owned(), "Enter".to_owned());
            let tree = &mut window.shell.tree;
            tree.key_down(enter, code, false, false, false);
            window.shell.pass();
        };
        hold(&mut window);
        assert_eq!(window.sent(), [Command::LinkKey(KEY)]);
        window.rest();
        hold(&mut window);
        assert_eq!(window.sent(), [], "{button}");
        window.touch(FAILED);
        window.rest();
        hold(&mut window);
        assert_eq!(window.sent(), [], "{button}");
        let enter = "Enter".to_owned();
        let tree = &mut window.shell.tree;
        tree.key_up(enter.clone(), enter, false, false, false);
        window.shell.key("Enter");
        assert_eq!(window.sent(), [Command::LinkKey(KEY)], "{button}");
    }
}

/// The parties are being asked, or another key is: nothing can be pressed,
/// and the words stay.
#[test]
fn the_buttons_wait_with_their_words() {
    for (state, left, right) in [
        ("answered", "Cancel", "Link key"),
        ("waits", "Later", "Link key"),
    ] {
        let mut window = Asked::on(party(state));
        assert_eq!(
            (window.word(LATER), window.word(LINK)),
            (left.into(), right.into())
        );
        window.shell.click(LATER);
        window.shell.click(LINK);
        assert_eq!(window.sent(), [], "{state}");
        let mut window = Asked::on(keys_page(state));
        window.shell.click(ROW);
        assert_eq!(window.sent(), [], "{state}");
        window.shell.click(REMOVE);
        // Another key being asked for does not keep this one.
        assert_eq!(window.sent().is_empty(), state == "answered");
    }
}

/// The menus of the voice block open upwards, over the card, and have the
/// presses there.
#[test]
fn a_menu_over_the_card_has_its_presses() {
    let mut window = Asked::on(party("one"));
    for (opens, menu) in [
        ("profile-line", "presence-menu"),
        ("stream-button", "stream-menu"),
    ] {
        window.shell.click(opens);
        window.shell.pass();
        window.sent();
        let (_, y, _, height) = window.shell.bounds(menu);
        let link = window.shell.bounds(LINK);
        // The part of the button that lies under the menu.
        let (top, end) = (link.1.max(y), (link.1 + link.3).min(y + height));
        assert!(
            top + 2.0 < end,
            "{menu} is not over it: {y} {height} {link:?}"
        );
        let at = (link.0 + link.2 / 2.0, f32::midpoint(top, end));
        window.shell.press_at(at, MouseButton::Left);
        let sent = window.sent();
        let on_the_card = [Command::LinkKey(KEY), Command::PutOffKeyLink];
        assert!(
            !sent.iter().any(|command| on_the_card.contains(command)),
            "{menu}: {sent:?}"
        );
        window.shell.key("Escape");
        window.shell.pass();
    }
}

/// The card goes while the keyboard is on it: nothing else is given it, and
/// the next Tab goes to the voice block.
#[test]
fn the_keyboard_goes_on_behind_a_card_that_went() {
    let mut window = Asked::on(party("one"));
    window.tab_to(LATER);
    window.shell.key("Enter");
    assert_eq!(window.sent(), [Command::PutOffKeyLink]);
    assert!(!window.shell.exists("key-request"));
    assert_eq!(window.shell.focused(), None);
    window.shell.key("Tab");
    assert_eq!(window.shell.focused().as_deref(), Some("profile-line"));
}

#[test]
fn the_card_says_how_far_it_is() {
    let mut window = Asked::on(party("two-keys"));
    let title = |window: &mut Asked| window.shell.text("key-request-title");
    assert_eq!(title(&mut window), "Link your key to Night Shift");
    window.touch(ASKED);
    assert_eq!(title(&mut window), "Windows is asking for your key");
    window.touch(KeyTouch {
        phase: TouchPhase::Ready,
        ..FAILED
    });
    assert_eq!(title(&mut window), "Not linked to Night Shift");
    let advice = "Plug in and touch \u{201c}YubiKey 5C NFC\u{201d}.";
    assert_eq!(window.shell.text("key-request-line"), advice);
}
