//! Messages of plugins in the chat of a phone: the word beside the name at
//! every place, the square picture, and what neither of them is.

mod common;

use common::{
    authors::{MARK, SQUARE, SYMBOL, is_word_in_measure, one, text, within},
    close,
    looks::{SIZES, cut, look, restless, texts},
    phone::Phone,
    phone_chat::{open, open_at},
};
use parties_ui::{
    Command,
    fixtures::{
        Pictures,
        plugins::{
            MESSAGE_ANSWER, MESSAGE_NAMESAKE, MESSAGE_PLUGIN, MESSAGE_PLUGIN_GONE,
            MESSAGE_PLUGIN_LONG, PLUGIN_NAMESAKE, glass_plugin_chat,
        },
    },
    model::{MessageId, ReplyReference, ShellState},
};

fn state() -> ShellState {
    glass_plugin_chat(&Pictures::none())
}

/// The chat with only these messages: a small phone has no more of them built
/// than fit. The plugin with the long name is answered.
fn only(messages: &[MessageId]) -> ShellState {
    let mut state = state();
    let long = state.chat.message(MESSAGE_PLUGIN_LONG).expect("a message");
    let long = ReplyReference {
        message: Some(long.id),
        author: long.author.clone(),
        avatar: long.avatar.clone(),
        excerpt: long.text.repeat(4),
    };
    let answer = state.chat.message_mut(MESSAGE_ANSWER).expect("a message");
    answer.reply_to = Some(long);
    let is_meant = |id: MessageId| messages.contains(&id);
    state.chat.items.retain(|item| match item {
        parties_ui::model::ChatItem::Message(entry) => is_meant(entry.id),
        _ => false,
    });
    state
}

fn long_name() -> String {
    let state = state();
    let long = state.chat.message(MESSAGE_PLUGIN_LONG).expect("a message");
    long.author.clone()
}

fn row(id: MessageId) -> String {
    format!("message-{}", id.0)
}

/// The mark in `place` is whole and stands after `name`.
fn is_marked(phone: &mut Phone, place: &str, named: &str) {
    let below = if phone.exists("sheet") {
        phone.in_sheet(place).1 - phone.bounds(place).1
    } else {
        0.0
    };
    let quads = phone.window.quads();
    let tree = &mut phone.window.tree;
    is_word_in_measure(tree, (&quads, below), place, named);
    let name = text(tree, place, named).rect;
    let word = text(tree, place, "Plugin").rect;
    let mark = one(tree, place, MARK).rect;
    assert_eq!(mark.h, 18.0, "{place}");
    assert!(close(mark.w, word.w + 12.0), "{place}: {mark:?}");
    assert!(close(mark.x - (name.x + name.w), 8.0), "{place}: {mark:?}");
    let (x, _, width, _) = phone.bounds(place);
    let is_in = mark.x >= x && mark.x + mark.w <= x + width + 0.01;
    assert!(is_in, "{place}: {mark:?} in {width} from {x}");
    assert!(!cut(phone).iter().any(|text| text == "Plugin"), "{place}");
}

#[test]
fn the_mark_stands_at_every_place_a_name_has_on_a_phone() {
    let long = long_name();
    for size in SIZES {
        for (id, name) in [
            (MESSAGE_PLUGIN, PLUGIN_NAMESAKE),
            (MESSAGE_PLUGIN_LONG, &long),
        ] {
            let what = format!("{name} at {size:?}");
            let mut phone = open_at(only(&[id]), size);
            let place = row(id);
            is_marked(&mut phone, &place, name);
            let picture = phone.bounds(&format!("{place}-picture"));
            assert_eq!((picture.2, picture.3), (44.0, 44.0), "{what}");
            let square = one(&mut phone.window.tree, &place, SQUARE).rect;
            assert_eq!((square.w, square.h), (36.0, 36.0), "{what}");
            look(&mut phone, &what, true);
            assert_eq!(restless(&mut phone), 0, "{what}");

            phone.window.model.dispatch(Command::ReplyTo(id));
            phone.settle();
            is_marked(&mut phone, "phone-reply", &format!("Replying to {name}"));
            assert!(within(&mut phone.window.tree, "phone-reply", SQUARE).is_empty());
            look(&mut phone, &format!("an answer to {what}"), true);
            phone.window.model.dispatch(Command::CancelReply);

            phone.window.model.dispatch(Command::OpenMessageMenu(id));
            phone.settle();
            is_marked(&mut phone, "phone-message-author", name);
            assert!(within(&mut phone.window.tree, "phone-message-author", SQUARE).is_empty());
            assert!(!phone.exists("phone-message-menu-report"));
            look(&mut phone, &format!("the menu of {what}"), true);
        }
    }
}

#[test]
fn an_answered_plugin_has_at_most_half_of_the_line_with_its_mark() {
    let long = long_name();
    for size in SIZES {
        let mut phone = open_at(only(&[MESSAGE_ANSWER]), size);
        let place = format!("{}-answers", row(MESSAGE_ANSWER));
        is_marked(&mut phone, &place, &long);
        let tree = &mut phone.window.tree;
        assert!(within(tree, &place, SQUARE).is_empty(), "{size:?}");
        let name = text(tree, &place, &long).rect;
        let mark = one(tree, &place, MARK).rect;
        let line = phone.bounds(&place).2;
        let both = mark.x + mark.w - name.x;
        assert!(both <= line / 2.0 + 0.5, "{both} of {line} at {size:?}");
        assert!(name.w > 0.0, "{size:?}: its first letters are there");
        // Who wrote the answer is a member.
        let heading = format!("{}-author", row(MESSAGE_ANSWER));
        assert!(within(&mut phone.window.tree, &heading, MARK).is_empty());
    }
}

#[test]
fn a_member_has_no_mark_whatever_they_are_called() {
    let mut state = only(&[MESSAGE_NAMESAKE]);
    let entry = state.chat.message_mut(MESSAGE_NAMESAKE).expect("a message");
    entry.author = "Plugin".to_owned();
    let mut phone = open(state);
    let place = row(MESSAGE_NAMESAKE);
    assert!(within(&mut phone.window.tree, &place, MARK).is_empty());
    assert!(within(&mut phone.window.tree, &place, SQUARE).is_empty());
    for command in [
        Command::ReplyTo(MESSAGE_NAMESAKE),
        Command::OpenMessageMenu(MESSAGE_NAMESAKE),
    ] {
        phone.window.model.dispatch(command);
        phone.settle();
    }
    for place in ["phone-reply", "phone-message-author"] {
        assert!(
            within(&mut phone.window.tree, place, MARK).is_empty(),
            "{place}"
        );
    }
    assert!(phone.exists("phone-message-menu-report"));
}

#[test]
fn a_removed_plugin_keeps_its_mark_and_its_signs_lead_nowhere() {
    let mut phone = open(only(&[MESSAGE_PLUGIN_GONE]));
    let place = row(MESSAGE_PLUGIN_GONE);
    is_marked(&mut phone, &place, "Queue");
    let tree = &mut phone.window.tree;
    assert_eq!(within(tree, &place, SYMBOL).len(), 1);
    assert_eq!(within(tree, &place, "dim").len(), 1);
    let signs = [MARK, SQUARE].map(|class| one(tree, &place, class).middle());
    let name = text(tree, &place, "Queue").middle();
    for at in signs.into_iter().chain([name]) {
        phone.tap(at);
        assert_eq!(phone.sent(), [], "{at:?}");
        assert!(!phone.exists("sheet"));
    }
}

/// The toolkit keeps what is said for its tools alone.
#[cfg(feature = "mcp")]
#[test]
fn a_message_of_a_plugin_is_called_by_who_wrote_it_and_when() {
    let mut phone = open(only(&[MESSAGE_PLUGIN_GONE, MESSAGE_NAMESAKE]));
    let mut called = |id: MessageId| {
        let element = phone.window.tree.get_element_by_id_mut(&row(id));
        element.expect("a row").description("a11y_name")
    };
    let name = called(MESSAGE_PLUGIN_GONE);
    assert_eq!(name.as_deref(), Some("Queue, plugin, 21:25"));
    assert_eq!(called(MESSAGE_NAMESAKE), None, "as it was before");
}

#[test]
fn the_line_that_is_answered_is_read_by_what_stands_in_it() {
    let long = long_name();
    for size in SIZES {
        let phone = open_at(only(&[MESSAGE_ANSWER]), size);
        let read = texts(&phone, &format!("{}-answers", row(MESSAGE_ANSWER)));
        assert_eq!(read[..2], [long.as_str(), "Plugin"], "{size:?}");
        assert!(read[2].starts_with("Four seats are left"), "{read:?}");
    }
}

/// One would be read in place of the excerpt.
#[cfg(feature = "mcp")]
#[test]
fn the_line_that_is_answered_has_no_name_of_its_own() {
    let mut phone = open(only(&[MESSAGE_ANSWER]));
    let line = format!("{}-answers", row(MESSAGE_ANSWER));
    let line = phone.window.tree.get_element_by_id_mut(&line);
    assert_eq!(line.expect("a line").description("a11y_name"), None);
}
