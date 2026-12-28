//! How the card comes, changes and goes.

use parties_ui::theme::motion::duration;

use crate::common::{Harness, close};
use crate::setting::{FAILED, change, party};

/// The party without the card, and with it.
fn without() -> (Harness, parties_ui::model::KeyRequest) {
    let mut state = party("one");
    let card = state.key_request.take().expect("the card");
    (Harness::moving(state), card)
}

/// The place of the voice block does not move, and what is over it is the
/// list's.
fn list_end(shell: &mut Harness) -> f32 {
    let list = shell.bounds("channel-list");
    list.1 + list.3
}

#[test]
fn the_card_takes_its_place_from_the_list_and_gives_it_back() {
    let (mut shell, card) = without();
    let (whole, voice) = (list_end(&mut shell), shell.bounds("voice-block"));
    change(&mut shell, |state| state.key_request = Some(card));
    let mut last = whole;
    for _ in 0..4 {
        shell.advance(duration::SLOW / 4);
        let end = list_end(&mut shell);
        assert!(end <= last, "{end} {last}");
        assert_eq!(shell.bounds("voice-block"), voice);
        last = end;
    }
    shell.settle();
    assert!(close(list_end(&mut shell), whole - 90.0));

    change(&mut shell, |state| state.key_request = None);
    // It fades in its place first.
    shell.advance(duration::SLOW * 2 / 5);
    assert!(close(list_end(&mut shell), whole - 90.0));
    shell.advance(duration::SLOW * 2 / 5);
    let end = list_end(&mut shell);
    assert!(end > whole - 90.0 && end < whole, "{end} of {whole}");
    shell.settle();
    assert_eq!(list_end(&mut shell), whole);
    assert_eq!(shell.bounds("voice-block"), voice);
}

/// The entrance keeps its last pose, and with it the height of the card: one
/// that gets another height has it at once, and does not come in again.
#[test]
fn a_card_that_grows_does_not_come_in_a_second_time() {
    let (mut shell, card) = without();
    let whole = list_end(&mut shell);
    change(&mut shell, |state| state.key_request = Some(card));
    shell.settle();
    let buttons = shell.bounds("key-request-link");
    for (touch, height) in [(Some(FAILED), 100.0), (None, 82.0), (Some(FAILED), 100.0)] {
        change(&mut shell, |state| {
            let card = state.key_request.as_mut().expect("the card");
            card.touch.failed = touch.is_some();
        });
        shell.advance(1);
        assert!(
            close(list_end(&mut shell), whole - height - 8.0),
            "{height}"
        );
        assert_eq!(shell.bounds("key-request").3, height);
        assert_eq!(shell.bounds("key-request-link"), buttons);
        shell.settle();
        assert!(
            close(list_end(&mut shell), whole - height - 8.0),
            "{height}"
        );
    }
}

#[test]
fn a_view_that_opens_with_the_card_opens_complete() {
    use parties_ui::{Command, model::View};
    let mut shell = Harness::moving(party("one"));
    let place = list_end(&mut shell);
    let party = shell.model.snapshot().switcher.view;
    shell.model.dispatch(Command::ShowView(View::Home));
    shell.pass();
    shell.settle();
    shell.model.dispatch(Command::ShowView(party));
    shell.pass();
    shell.advance(1);
    let voice = shell.bounds("voice-block");
    let list = shell.bounds("channel-list");
    assert!(
        close(voice.1 - (list.1 + list.3), 90.0 + 8.0),
        "{voice:?} {list:?}"
    );
    shell.settle();
    assert_eq!(list_end(&mut shell), place);
}

/// With as little motion as there can be, the card is there at once.
#[test]
fn without_motion_the_card_is_there_at_once() {
    let mut state = party("one");
    let card = state.key_request.take();
    let mut shell = Harness::with(state);
    let whole = list_end(&mut shell);
    change(&mut shell, |state| state.key_request = card);
    assert!(close(list_end(&mut shell), whole - 90.0));
    change(&mut shell, |state| state.key_request = None);
    assert_eq!(list_end(&mut shell), whole);
}
