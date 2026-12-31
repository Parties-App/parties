//! The viewer on a picture a plugin sent, in the window and on a phone: beside
//! the name of the plugin stands the word that says it is one, whoever else has
//! that name and however long it is.

mod common;

use common::{
    Harness, audit,
    authors::{MARK, SQUARE, is_word_in_measure, one, read_in, text, within},
    close,
    looks::{self, SIZES, cut, look, texts},
    phone::Phone,
    viewer::opened_in,
};
use parties_ui::{
    Command, ShellModel,
    fixtures::{
        ATTACHMENT_SCOREBOARD, Pictures,
        plugins::{
            MESSAGE_NAMESAKE, MESSAGE_PLUGIN, MESSAGE_PLUGIN_LONG, PLUGIN_NAMESAKE,
            glass_plugin_picture,
        },
    },
    model::ShellState,
    theme::metrics::{WINDOW_HEIGHT, WINDOW_MIN_HEIGHT, WINDOW_MIN_WIDTH, WINDOW_WIDTH},
};

const WINDOWS: [(u32, u32); 2] = [
    (WINDOW_WIDTH, WINDOW_HEIGHT),
    (WINDOW_MIN_WIDTH, WINDOW_MIN_HEIGHT),
];
const WHEN: &str = "Today, 21:20";

/// The plugin with the name of a member, and one with the longest name.
fn names() -> [String; 2] {
    let state = glass_plugin_picture(&Pictures::none());
    let long = state.chat.message(MESSAGE_PLUGIN_LONG).expect("a message");
    [PLUGIN_NAMESAKE.to_owned(), long.author.clone()]
}

fn sent_by(name: &str) -> ShellState {
    let mut state = glass_plugin_picture(&Pictures::none());
    let message = state.chat.message_mut(MESSAGE_PLUGIN).expect("a message");
    name.clone_into(&mut message.author);
    state
}

/// The same picture, sent by a member of this name.
fn sent_by_member(name: &str) -> ShellState {
    let mut state = sent_by(name);
    let member = state.chat.message(MESSAGE_NAMESAKE).expect("a message");
    let avatar = member.avatar.clone();
    let message = state.chat.message_mut(MESSAGE_PLUGIN).expect("a message");
    message.avatar = avatar;
    state
}

fn in_window(state: ShellState, size: (u32, u32)) -> Harness {
    let mut shell = Harness::on_model_in(ShellModel::new(state), false, size);
    let open = Command::OpenPicture(ATTACHMENT_SCOREBOARD);
    shell.model.dispatch(open);
    shell.pass();
    shell.pass();
    shell
}

fn on_phone(state: ShellState, size: (u32, u32)) -> Phone {
    opened_in(state, size, ATTACHMENT_SCOREBOARD)
}

#[test]
fn the_bar_of_the_window_has_the_name_the_mark_and_the_time() {
    let [short, long] = names();
    // The smallest window has room for the longest name a server of ours gives,
    // and not for this one.
    let too_long = long.repeat(3);
    for size in WINDOWS {
        for name in [&short, &long, &too_long] {
            let what = format!("{name} at {size:?}");
            let mut shell = in_window(sent_by(name), size);
            let quads = shell.quads();
            let tree = &mut shell.tree;
            is_word_in_measure(tree, (&quads, 0.0), "viewer-sent", name);
            let square = one(tree, "viewer-bar", SQUARE).rect;
            assert_eq!((square.w, square.h), (28.0, 28.0), "{what}");
            let mark = one(tree, "viewer-sent", MARK).rect;
            let of_name = text(tree, "viewer-sent", name).rect;
            let when = text(tree, "viewer-sent", WHEN).rect;
            assert!(close(mark.x - (of_name.x + of_name.w), 6.0), "{what}");
            assert!(close(when.x - (mark.x + mark.w), 6.0), "{what}");
            assert_eq!(audit::audit(tree, true), [""; 0], "{what}");

            // Three parts and no more, of which the name alone may be cut.
            let read = read_in(tree, "viewer-sent");
            assert_eq!(read, [name.as_str(), "Plugin", WHEN], "{what}");
            let nodes = audit::nodes(tree);
            for at in audit::cut_short(tree, &nodes) {
                let text = nodes[at].text.as_deref();
                assert!(!matches!(text, Some("Plugin" | WHEN)), "{what}: {text:?}");
            }
            let (x, _, width, _) = shell.bounds("viewer-sent");
            assert!(when.x + when.w <= x + width + 0.01, "{what}: {when:?}");
        }
    }
}

#[test]
fn the_line_of_a_member_in_the_bar_is_one_text_whatever_they_are_called() {
    for name in [PLUGIN_NAMESAKE, "Plugin"] {
        let mut shell = in_window(sent_by_member(name), WINDOWS[1]);
        assert_eq!(shell.text("viewer-sent"), format!("{name} · {WHEN}"));
        for class in [MARK, SQUARE] {
            assert!(within(&mut shell.tree, "viewer-bar", class).is_empty());
        }
    }
}

#[test]
fn the_chip_of_a_phone_has_the_mark_in_its_first_line() {
    for size in SIZES {
        for name in names() {
            let what = format!("{name} at {size:?}");
            let mut phone = on_phone(sent_by(&name), size);
            let chip = "phone-viewer-from";
            assert_eq!(texts(&phone, chip), [name.as_str(), "Plugin", WHEN]);
            let quads = phone.window.quads();
            let tree = &mut phone.window.tree;
            is_word_in_measure(tree, (&quads, 0.0), chip, &name);
            let square = one(tree, chip, SQUARE).rect;
            assert_eq!((square.w, square.h), (28.0, 28.0), "{what}");
            let mark = one(tree, chip, MARK).rect;
            let of_name = text(tree, chip, &name).rect;
            let when = text(tree, chip, WHEN).rect;
            assert!(close(mark.x - (of_name.x + of_name.w), 8.0), "{what}");
            assert!(when.y >= mark.y + mark.h - 1.0, "{what}: the second line");
            let (x, _, width, _) = phone.bounds(chip);
            assert!(
                mark.x + mark.w <= x + width - 14.0 + 0.01,
                "{what}: {mark:?}"
            );
            let cut = cut(&phone);
            assert!(!cut.iter().any(|text| text == "Plugin" || text == WHEN));
            look(&mut phone, &what, true);
        }
    }
}

#[test]
fn the_chip_of_a_member_has_no_mark_whatever_they_are_called() {
    for name in [PLUGIN_NAMESAKE, "Plugin"] {
        let mut phone = on_phone(sent_by_member(name), looks::SIZES[0]);
        // The letter stands in their round picture.
        let written = texts(&phone, "phone-viewer-from");
        assert_eq!(written, ["M", name, WHEN]);
        for class in [MARK, SQUARE] {
            let tree = &mut phone.window.tree;
            assert!(within(tree, "phone-viewer-from", class).is_empty());
        }
    }
}

/// The toolkit keeps what is said for its tools alone.
#[cfg(feature = "mcp")]
#[test]
fn the_picture_on_a_phone_is_said_to_be_of_a_plugin() {
    let says = |state| {
        let mut phone = on_phone(state, looks::SIZES[0]);
        let id = format!("phone-viewer-picture-{ATTACHMENT_SCOREBOARD}");
        let picture = phone.window.tree.get_element_by_id_mut(&id);
        picture.expect("a picture").description("a11y_name")
    };
    assert_eq!(
        says(sent_by(PLUGIN_NAMESAKE)).as_deref(),
        Some("scoreboard-final.png, Maks, plugin · Today, 21:20")
    );
    assert_eq!(
        says(sent_by_member(PLUGIN_NAMESAKE)).as_deref(),
        Some("scoreboard-final.png, Maks · Today, 21:20")
    );
}
