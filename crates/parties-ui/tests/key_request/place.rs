//! Where the card stands, and what gives it its room.

use lurq::app::events::ScrollPhase;
use parties_ui::{
    ShellModel,
    model::ShellState,
    theme::metrics::{WINDOW_MIN_HEIGHT, WINDOW_MIN_WIDTH},
};

use crate::common::{Harness, close};
use crate::setting::{change, keys_page, party};

const SMALLEST: (u32, u32) = (WINDOW_MIN_WIDTH, WINDOW_MIN_HEIGHT);
/// The least height the rooms and channels keep.
const LIST_LEAST: f32 = 220.0;

fn window(state: ShellState, size: (u32, u32)) -> Harness {
    Harness::on_model_in(ShellModel::new(state), false, size)
}

fn turn(shell: &mut Harness, by: f32) {
    let (x, _, width, _) = shell.bounds("left-panel");
    let (_, y, _, height) = shell.bounds("party-header");
    let at = (x + width / 2.0, y + height + 40.0);
    shell.tree.scroll(at.0, at.1, 0.0, by, ScrollPhase::Scroll);
    shell.pass();
}

fn types(shell: &mut Harness, text: &str) {
    for letter in text.chars() {
        shell.key(&letter.to_string());
    }
}

#[test]
fn the_card_has_its_height_and_the_list_gives_it() {
    for (state, height) in [("one", 82.0), ("more", 100.0), ("failed", 100.0)] {
        let mut shell = window(party(state), SMALLEST);
        let card = shell.bounds("key-request");
        let voice = shell.bounds("voice-block");
        let panel = shell.bounds("left-panel");
        assert_eq!((card.2, card.3), (248.0, height), "{state}");
        assert!(close(card.1 + card.3 + 8.0, voice.1), "{card:?} {voice:?}");
        assert!(close(voice.1 + voice.3, panel.1 + panel.3 - 8.0));
        let mut without = window(party(state), SMALLEST);
        change(&mut without, |state| state.key_request = None);
        assert_eq!(without.bounds("voice-block"), voice, "the block stays");
        let header = shell.bounds("party-header");
        let list = card.1 - 8.0 - (header.1 + header.3);
        assert!(list >= LIST_LEAST, "{state}: the list has {list}");
        // Both ends of the list are reached.
        let top = header.1 + header.3;
        let first = shell.bounds("room-1");
        assert!(first.1 >= top, "{first:?} under {top}");
        turn(&mut shell, -5000.0);
        let texts = shell.bounds("text-channels");
        let end = texts.1 + texts.3;
        assert!(end <= card.1 - 8.0 + 0.5, "{end} over {card:?}");
        turn(&mut shell, 5000.0);
        assert_eq!(shell.bounds("room-1"), first);
    }
}

/// The card comes while the user types, and while the list is scrolled.
#[test]
fn the_composer_and_the_list_stay_as_they_were() {
    let mut state = party("one");
    state.draft.clear();
    let card = state.key_request.take();
    let mut shell = window(state, SMALLEST);
    shell.click("composer-input");
    types(&mut shell, "good eve");
    let first = shell.bounds("room-1");
    turn(&mut shell, -30.0);
    let scrolled = shell.bounds("room-1");
    assert!(scrolled.1 < first.1, "the list turned");
    let typed = shell.model.snapshot().draft;
    assert_eq!(typed, "good eve");
    change(&mut shell, |state| state.key_request = card);
    assert!(shell.exists("key-request"));
    assert_eq!(shell.focused().as_deref(), Some("composer-input"));
    assert_eq!(shell.bounds("room-1"), scrolled);
    types(&mut shell, "ning");
    assert_eq!(shell.model.snapshot().draft, "good evening");
    change(&mut shell, |state| state.key_request = None);
    assert_eq!(shell.bounds("room-1"), scrolled);
    assert_eq!(shell.focused().as_deref(), Some("composer-input"));
}

/// The row of the key is higher with its line, and the list as high as its
/// rows.
#[test]
fn the_row_of_the_key_has_room_for_its_line() {
    for size in [SMALLEST, (1440, 900), (1920, 1080)] {
        let mut shell = window(keys_page("one"), size);
        let list = shell.bounds("keys-list");
        let rows: Vec<_> = (1..=3)
            .map(|key| shell.bounds(&format!("key-{key}")))
            .collect();
        let last = rows[2];
        assert!(last.3 >= 75.0, "{last:?}");
        let end = last.1 + last.3;
        assert!(close(end, list.1 + list.3), "{end} {list:?} at {size:?}");
        let line = shell.bounds("key-3-missing");
        assert!(line.1 + line.3 <= end, "{line:?} {end}");
    }
}
