//! Messages of plugins in the chat of the window: the word beside the name, the
//! square picture, and what both hang on. In the window as it is designed and in
//! the smallest one.

mod common;

use std::{io::Cursor, time::Duration};

use common::{
    Harness, audit,
    authors::{MARK, SQUARE, SYMBOL, is_word_in_measure, one, read_in, text, within},
    close,
};
use lurq::{
    images::wait_for_decoded_images, layout::quad::QuadContent, node::CursorIcon, svg::SvgData,
};
use parties_ui::{
    Command, ShellModel,
    components::icon::Icon,
    fixtures::{
        Pictures,
        plugins::{
            MESSAGE_ANSWER, MESSAGE_ANSWER_GONE, MESSAGE_NAMESAKE, MESSAGE_PLUGIN,
            MESSAGE_PLUGIN_GONE, MESSAGE_PLUGIN_LONG, PLUGIN_NAMESAKE, glass_plugin_chat,
        },
    },
    model::{
        AuthorPicture, Avatar, Message, MessageId, Picture, PluginPicture, ReplyReference,
        ShellState,
    },
    theme::{
        Tokens,
        metrics::{WINDOW_HEIGHT, WINDOW_MIN_HEIGHT, WINDOW_MIN_WIDTH, WINDOW_WIDTH},
    },
};

const SIZES: [(u32, u32); 2] = [
    (WINDOW_WIDTH, WINDOW_HEIGHT),
    (WINDOW_MIN_WIDTH, WINDOW_MIN_HEIGHT),
];
const MARK_HEIGHT: f32 = 18.0;

fn state() -> ShellState {
    glass_plugin_chat(&Pictures::none())
}

fn message(state: &mut ShellState, id: MessageId) -> &mut Message {
    state.chat.message_mut(id).expect("a message")
}

fn open(state: ShellState, size: (u32, u32)) -> Harness {
    let mut shell = Harness::on_model_in(ShellModel::new(state), false, size);
    assert!(wait_for_decoded_images(Duration::from_secs(20)));
    shell.pass();
    shell.pass();
    shell
}

/// An icon nothing else in these tests has: the toolkit has decoded none like it,
/// so it is not there when the message is drawn with it first.
fn icon() -> Picture {
    let picture = image::RgbImage::from_pixel(256, 256, image::Rgb([200, 40, 90]));
    let mut png = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(picture)
        .write_to(&mut png, image::ImageFormat::Png)
        .expect("a picture");
    Picture::from_bytes(png.into_inner())
}

fn row(id: MessageId) -> String {
    format!("message-{}", id.0)
}

/// The mark in `place` stands `gap` after `name` and is whole.
fn is_marked(shell: &mut Harness, place: &str, named: &str, gap: f32) {
    let whole = one(&mut shell.tree, &row(MESSAGE_PLUGIN), MARK).width();
    let name = text(&shell.tree, place, named).rect;
    let mark = one(&mut shell.tree, place, MARK).rect;
    assert_eq!(mark.h, MARK_HEIGHT, "{place}");
    assert_eq!(mark.w, whole, "{place}: the mark gave way");
    assert!(close(mark.x - (name.x + name.w), gap), "{place}: {mark:?}");
    let word = text(&shell.tree, place, "Plugin").rect;
    assert!(close(word.x - mark.x, 6.0) && close(mark.w - word.w, 12.0));
    let (mark, name) = (mark.y + mark.h / 2.0, name.y + name.h / 2.0);
    assert!((mark - name).abs() <= 1.0, "{place}: on one line");
    let quads = shell.quads();
    is_word_in_measure(&mut shell.tree, (&quads, 0.0), place, named);
}

/// The square in `place` is so large, with these corners and a line over it.
fn is_square(shell: &mut Harness, place: &str, size: f32, radius: f32) {
    let square = one(&mut shell.tree, place, SQUARE).rect;
    assert_eq!((square.w, square.h), (size, size), "{place}");
    let line = Tokens::for_light(shell.model.light()).menu.border_top;
    let framed = shell.quads().iter().any(|quad| {
        let border = quad.border.as_ref().and_then(|border| border.top.as_ref());
        (quad.x, quad.y, quad.width, quad.height) == (square.x, square.y, size, size)
            && quad.border_radius.map(|corner| corner.top_left) == Some(radius)
            && border.is_some_and(|border| border.color == line)
    });
    assert!(framed, "{place}: a line of {radius}");
}

/// The side of the symbol of plugins in `place`; none where there is an icon.
fn symbol(shell: &mut Harness, place: &str) -> Option<f32> {
    let color = Tokens::for_light(shell.model.light()).text_secondary;
    let puzzle = SvgData::from_str(Icon::Puzzle.svg()).with_fill(color);
    let square = one(&mut shell.tree, place, SQUARE).rect;
    let quads = shell.quads();
    let drawn = quads.iter().find(|quad| {
        let middle = (quad.x + quad.width / 2.0, quad.y + quad.height / 2.0);
        matches!(&quad.content, QuadContent::Svg { data } if data.id() == puzzle.id())
            && close(middle.0, square.x + square.w / 2.0)
            && close(middle.1, square.y + square.h / 2.0)
    });
    let drawn = drawn.map(|quad| quad.width);
    let is_there = !within(&mut shell.tree, place, SYMBOL).is_empty();
    assert_eq!(drawn.is_some(), is_there, "{place}");
    drawn
}

#[test]
fn a_message_and_an_answer_to_one_have_the_mark_and_the_square() {
    for size in SIZES {
        let mut shell = open(state(), size);
        let said = row(MESSAGE_PLUGIN);
        is_marked(&mut shell, &said, PLUGIN_NAMESAKE, 8.0);
        is_square(&mut shell, &said, 36.0, 8.0);
        assert_eq!(symbol(&mut shell, &said), None, "it has its icon");
        let mark = one(&mut shell.tree, &said, MARK).rect;
        let time = text(&shell.tree, &said, "21:20").rect;
        assert!(close(time.x - (mark.x + mark.w), 8.0), "{time:?}");

        // The author of this one is a member: all there is belongs to the line
        // that is answered.
        let answer = row(MESSAGE_ANSWER);
        is_marked(&mut shell, &answer, PLUGIN_NAMESAKE, 6.0);
        is_square(&mut shell, &answer, 16.0, 4.0);
        let mark = one(&mut shell.tree, &answer, MARK).rect;
        assert!(mark.y < text(&shell.tree, &answer, "Sara").rect.y);

        // "edited" and the time are after the mark, and whole.
        let long = row(MESSAGE_PLUGIN_LONG);
        let mark = one(&mut shell.tree, &long, MARK).rect;
        let time = text(&shell.tree, &long, "21:24").rect;
        assert!(close(time.x - (mark.x + mark.w), 8.0));
        assert!(text(&shell.tree, &long, "edited").rect.x > time.x + time.w);
        assert_eq!(audit::audit(&shell.tree, true), [""; 0], "{size:?}");
    }
}

#[test]
fn the_lists_of_the_header_and_the_line_over_the_composer_have_the_mark() {
    for size in SIZES {
        let mut shell = open(state(), size);
        let long = shell.model.snapshot();
        let long = long.chat.message(MESSAGE_PLUGIN_LONG).expect("a message");
        let long = long.author.clone();
        for (opens, list) in [
            (Command::TogglePinned, "pinned"),
            (Command::ToggleSearch, "found"),
        ] {
            shell.model.dispatch(opens);
            if list == "found" {
                shell.model.chat_search_signal().set("the".to_owned());
                shell.model.dispatch(Command::RunSearch);
            }
            shell.pass();
            for (id, name) in [
                (MESSAGE_PLUGIN, PLUGIN_NAMESAKE),
                (MESSAGE_PLUGIN_LONG, &long),
            ] {
                let found = format!("chat-drawer-message-{}", id.0);
                is_marked(&mut shell, &found, name, 8.0);
                is_square(&mut shell, &found, 28.0, 8.0);
            }
            assert_eq!(audit::audit(&shell.tree, true), [""; 0], "{size:?} {list}");
        }
        // What is found of a member has none.
        let member = format!("chat-drawer-message-{}", MESSAGE_NAMESAKE.0);
        assert!(shell.exists(&member));
        assert_eq!(within(&mut shell.tree, &member, MARK).len(), 0);
        assert_eq!(within(&mut shell.tree, &member, SQUARE).len(), 0);
        shell.model.dispatch(Command::ToggleSearch);

        for (id, name) in [
            (MESSAGE_PLUGIN, PLUGIN_NAMESAKE),
            (MESSAGE_PLUGIN_LONG, &long),
        ] {
            shell.model.dispatch(Command::ReplyTo(id));
            shell.pass();
            let words = format!("Replying to {name}");
            is_marked(&mut shell, "composer-mode", &words, 8.0);
            assert_eq!(within(&mut shell.tree, "composer-mode", SQUARE).len(), 0);
            // A name this long leaves the excerpt after it no room, which gives
            // way first.
            if name == PLUGIN_NAMESAKE {
                assert_eq!(audit::audit(&shell.tree, true), [""; 0], "{size:?}");
            }
        }
        shell.model.dispatch(Command::ReplyTo(MESSAGE_NAMESAKE));
        shell.pass();
        assert_eq!(within(&mut shell.tree, "composer-mode", MARK).len(), 0);
    }
}

#[test]
fn a_long_name_gives_way_after_the_excerpt_and_the_mark_never() {
    let mut state = state();
    let long = message(&mut state, MESSAGE_PLUGIN_LONG).clone();
    message(&mut state, MESSAGE_ANSWER).reply_to = Some(ReplyReference {
        message: Some(long.id),
        author: long.author.clone(),
        avatar: long.avatar.clone(),
        excerpt: long.text.repeat(4),
    });
    let mut shell = open(state, SIZES[1]);
    for (place, gap) in [(row(MESSAGE_PLUGIN_LONG), 8.0), (row(MESSAGE_ANSWER), 6.0)] {
        is_marked(&mut shell, &place, &long.author, gap);
        let (x, _, width, _) = shell.bounds(&place);
        let mark = one(&mut shell.tree, &place, MARK).rect;
        assert!(mark.x + mark.w <= x + width, "{place}");
    }
    // In a panel as narrow as this the name of the message is cut, and the
    // excerpt of the answer is gone before the name is.
    let nodes = audit::nodes(&shell.tree);
    let cut = audit::cut_short(&shell.tree, &nodes);
    let cut: Vec<_> = cut
        .iter()
        .filter_map(|at| nodes[*at].text.clone())
        .collect();
    assert!(cut.contains(&long.author), "{cut:?}");
    assert!(!cut.iter().any(|text| text == "Plugin"), "{cut:?}");
}

#[test]
fn the_symbol_stands_where_there_is_no_icon_and_is_dim_once_the_plugin_is_gone() {
    let mut state = state();
    let long = message(&mut state, MESSAGE_PLUGIN_LONG).clone();
    message(&mut state, MESSAGE_ANSWER).reply_to = Some(ReplyReference {
        message: Some(long.id),
        author: long.author.clone(),
        avatar: long.avatar.clone(),
        excerpt: long.text,
    });
    message(&mut state, MESSAGE_PLUGIN_GONE).pinned = true;
    let mut shell = open(state, SIZES[0]);
    shell.model.dispatch(Command::TogglePinned);
    shell.pass();
    let list = |id: MessageId| format!("chat-drawer-message-{}", id.0);
    for (place, size, is_gone) in [
        (row(MESSAGE_PLUGIN_LONG), 20.0, false),
        (row(MESSAGE_ANSWER), 11.0, false),
        (list(MESSAGE_PLUGIN_LONG), 16.0, false),
        (row(MESSAGE_PLUGIN_GONE), 20.0, true),
        (row(MESSAGE_ANSWER_GONE), 11.0, true),
        (list(MESSAGE_PLUGIN_GONE), 16.0, true),
    ] {
        assert_eq!(symbol(&mut shell, &place), Some(size), "{place}");
        let dim = within(&mut shell.tree, &place, "dim").len();
        assert_eq!(dim, usize::from(is_gone), "{place}");
        // The mark is the same whatever became of the plugin.
        assert_eq!(within(&mut shell.tree, &place, MARK).len(), 1, "{place}");
    }
    let there = within(&mut shell.tree, &row(MESSAGE_PLUGIN), "dim");
    assert!(there.is_empty());
}

#[test]
fn an_icon_that_comes_takes_the_place_of_the_symbol_wherever_it_stands() {
    let mut shell = open(state(), SIZES[0]);
    let place = row(MESSAGE_PLUGIN_LONG);
    assert!(symbol(&mut shell, &place).is_some());
    let gives = |shell: &mut Harness, icon: Picture| {
        let mut state = shell.model.snapshot();
        message(&mut state, MESSAGE_PLUGIN_LONG).avatar = AuthorPicture::Plugin(PluginPicture {
            icon: Some(icon),
            is_gone: false,
        });
        shell.model.apply(state);
        shell.pass();
        assert!(wait_for_decoded_images(Duration::from_secs(20)));
        shell.pass();
        shell.pass();
    };
    // One that cannot be read changes nothing.
    gives(&mut shell, Picture::from_bytes(vec![7; 64]));
    assert!(symbol(&mut shell, &place).is_some());
    gives(&mut shell, icon());
    assert_eq!(symbol(&mut shell, &place), None);
    let square = one(&mut shell.tree, &place, SQUARE).rect;
    let drawn = shell.quads().iter().any(|quad| {
        let at = (quad.x, quad.y, quad.width, quad.height);
        matches!(quad.content, QuadContent::Image { .. })
            && at == (square.x, square.y, square.w, square.h)
    });
    assert!(drawn, "it fills the square");
}

#[test]
fn the_mark_hangs_on_the_plugin_and_not_on_a_name() {
    let mut state = state();
    message(&mut state, MESSAGE_NAMESAKE).author = "Plugin".to_owned();
    let deleted = message(&mut state, MESSAGE_ANSWER_GONE);
    deleted.reply_to = Some(ReplyReference {
        message: None,
        author: String::new(),
        avatar: Avatar::monogram("").into(),
        excerpt: "Original message was deleted".to_owned(),
    });
    for size in SIZES {
        let mut shell = open(state.clone(), size);
        for id in [MESSAGE_NAMESAKE, MESSAGE_ANSWER_GONE] {
            for class in [MARK, SQUARE] {
                let found = within(&mut shell.tree, &row(id), class);
                assert!(found.is_empty(), "{size:?} {id:?} {class}");
            }
        }
        let plugin = row(MESSAGE_PLUGIN);
        is_marked(&mut shell, &plugin, PLUGIN_NAMESAKE, 8.0);
    }
}

#[test]
fn name_picture_and_mark_lead_nowhere_and_nobody_is_reported() {
    let mut shell = open(state(), SIZES[1]);
    let place = row(MESSAGE_PLUGIN);
    let before = shell.model.snapshot();
    let places = [
        text(&shell.tree, &place, PLUGIN_NAMESAKE).middle(),
        one(&mut shell.tree, &place, SQUARE).middle(),
        one(&mut shell.tree, &place, MARK).middle(),
    ];
    let mark = one(&mut shell.tree, &place, MARK).rect;
    for at in places {
        shell.move_to(at);
        assert_ne!(shell.tree.cursor(), CursorIcon::Pointer, "{at:?}");
        shell.click_at(at);
        shell.pass();
        assert_eq!(shell.model.snapshot(), before, "{at:?}");
        assert_eq!(shell.focused(), None, "{at:?}");
        let now = one(&mut shell.tree, &place, MARK).rect;
        assert_eq!(now, mark, "nothing about it changes under the pointer");
    }
    shell
        .model
        .dispatch(Command::OpenMessageMenu(MESSAGE_PLUGIN));
    shell.pass();
    assert!(shell.exists("message-menu-copy") && !shell.exists("message-menu-report"));
    shell
        .model
        .dispatch(Command::OpenMessageMenu(MESSAGE_NAMESAKE));
    shell.pass();
    assert!(shell.exists("message-menu-report"));
}

/// The toolkit keeps what is said for its tools alone.
#[cfg(feature = "mcp")]
#[test]
fn a_message_of_a_plugin_is_called_by_who_wrote_it_and_when() {
    let mut shell = open(state(), SIZES[1]);
    let mut called = |id: MessageId| {
        let element = shell.tree.get_element_by_id_mut(&row(id)).expect("a row");
        element.description("a11y_name")
    };
    assert_eq!(
        called(MESSAGE_PLUGIN).as_deref(),
        Some("Maks, plugin, 21:20")
    );
    assert_eq!(called(MESSAGE_NAMESAKE), None, "as it was before");
}

#[test]
fn the_line_that_is_answered_is_read_by_what_stands_in_it() {
    let state = state();
    let excerpt = state.chat.message(MESSAGE_PLUGIN).expect("a message");
    for size in SIZES {
        let shell = open(state.clone(), size);
        let read = read_in(&shell.tree, &format!("{}-answers", row(MESSAGE_ANSWER)));
        assert_eq!(read, [PLUGIN_NAMESAKE, "Plugin", &excerpt.text], "{size:?}");
    }
}

/// One would be read in place of the excerpt.
#[cfg(feature = "mcp")]
#[test]
fn the_line_that_is_answered_has_no_name_of_its_own() {
    let mut shell = open(state(), SIZES[1]);
    let line = format!("{}-answers", row(MESSAGE_ANSWER));
    let line = shell.tree.get_element_by_id_mut(&line).expect("a line");
    assert_eq!(line.description("a11y_name"), None);
}
