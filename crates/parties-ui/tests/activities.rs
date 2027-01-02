//! What plugins run in the voice channels, as the window draws it: a line for
//! each in the list, the button and the menu in the head of the channel.

mod common;

use std::sync::{Arc, Mutex};

use common::{
    Harness,
    audit::{self, nodes},
    close,
};
use lurq::{
    app::events::MouseButton,
    layout::quad::{Quad, QuadContent},
    node::color::Color,
};
use parties_ui::{
    Command, ShellModel,
    commands::ActivityCommand,
    fixtures::{
        NIGHT_SHIFT, Pictures, ROOM_GENERAL,
        activities::{
            MUSIC, POKER, WORD_DUEL, activity_rows, activity_rows_of_every_kind, glass_activities,
            glass_activity_menu, line, many_activity_rows,
        },
    },
    model::{ActivityRef, ActivityRow, ActivityStanding, Layer, Picture, Popup, ShellState, View},
    theme::{
        LightId, Tokens,
        metrics::{WINDOW_MIN_HEIGHT, WINDOW_MIN_WIDTH},
    },
};

fn rooms() -> ShellState {
    glass_activities(&Pictures::none())
}

fn menu(rows: Vec<ActivityRow>) -> ShellState {
    glass_activity_menu(&Pictures::none(), rows)
}

fn of(activity: ActivityRef) -> String {
    format!("activity-{}", activity.id)
}

/// A window that writes down what it is asked for and does none of it.
fn listening(state: ShellState) -> (Harness, Arc<Mutex<Vec<Command>>>) {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let log = asked.clone();
    let model = ShellModel::with_handler(
        state,
        Arc::new(move |_, command| log.lock().unwrap().push(command)),
    );
    (Harness::on_model(model, false), asked)
}

fn activities(asked: &Mutex<Vec<Command>>) -> Vec<ActivityCommand> {
    let commands = std::mem::take(&mut *asked.lock().unwrap());
    let of_activities = |command| match command {
        Command::Activities(command) => Some(command),
        _ => None,
    };
    commands.into_iter().filter_map(of_activities).collect()
}

fn rgb(color: Color) -> [u8; 3] {
    [color.r(), color.g(), color.b()]
}

/// The color of the text that is drawn in the element.
fn color(shell: &mut Harness, id: &str) -> [u8; 3] {
    let (x, y, width, height) = shell.bounds(id);
    let inside =
        |quad: &Quad| (x..x + width).contains(&quad.x) && (y - 3.0..y + height).contains(&quad.y);
    let quads = shell.quads();
    let mut colors = quads.iter().filter(|quad| inside(quad)).filter_map(|quad| {
        let QuadContent::Text { style, .. } = &quad.content else {
            return None;
        };
        Some(rgb(style.color))
    });
    colors.next().expect("a text")
}

/// Whose element has the keyboard.
fn focus_is_in(shell: &Harness, id: &str) -> bool {
    let Some(focused) = shell.tree.focused_element() else {
        return false;
    };
    let nodes = nodes(&shell.tree);
    let at = nodes.iter().position(|node| node.node == focused.node_id());
    at.is_some_and(|at| audit::is_in(&nodes, at, id))
}

fn put(shell: &mut Harness, id: &str) {
    shell.tree.get_element_by_id_mut(id).expect("it").focus();
    shell.pass();
}

/// A1.
#[test]
fn the_lines_stand_first_under_their_channels() {
    let mut shell = Harness::with(rooms());
    for (room, lines, first) in [
        ("room-1", vec![POKER, MUSIC], "own-room-row"),
        ("room-2", vec![WORD_DUEL], "room-2-member-6"),
    ] {
        let row = shell.bounds(room);
        let mut top = row.1 + row.3;
        for activity in lines {
            let line = shell.bounds(&of(activity));
            assert!(close(line.3, 28.0), "{line:?}");
            assert!(line.1 >= top && line.1 < top + 8.0, "{room}: {line:?}");
            top = line.1 + line.3;
        }
        assert!(shell.bounds(first).1 >= top, "{room}");
    }
}

#[test]
fn the_line_of_the_own_channel_is_in_the_accent() {
    for light in LightId::ALL {
        let mut state = rooms();
        state.light = light;
        let mut shell = Harness::with(state);
        let tokens = Tokens::for_light(light);
        let (own, other) = (rgb(tokens.accent_text), rgb(tokens.text_secondary));
        assert_eq!(color(&mut shell, &of(POKER)), own, "{light:?}");
        assert_eq!(color(&mut shell, &of(WORD_DUEL)), other, "{light:?}");
    }
}

#[test]
fn a_line_follows_what_its_plugin_says() {
    let mut shell = Harness::with(rooms());
    let says = |shell: &Harness, text: &str| {
        let nodes = nodes(&shell.tree);
        nodes.iter().any(|node| node.text.as_deref() == Some(text))
    };
    assert!(says(&shell, "Round 3 of 5"));
    let mut state = rooms();
    state.activities.rooms[1].lines[0].text = "Round 4 of 5".to_owned();
    shell.model.apply(state.clone());
    shell.pass();
    assert!(says(&shell, "Round 4 of 5"));
    assert!(!says(&shell, "Round 3 of 5"));
    state.activities.rooms.pop();
    shell.model.apply(state.clone());
    shell.pass();
    assert!(!shell.exists(&of(WORD_DUEL)));
    // One begins where there was none.
    shell.model.apply(rooms());
    shell.pass();
    assert!(says(&shell, "Round 3 of 5"));
}

/// The list is long and the plugins talk: only the lines of the channel are
/// drawn anew, and the list is not.
#[test]
fn a_status_draws_the_lines_of_its_channel_and_nothing_else() {
    let mut shell = Harness::with(rooms());
    let mut state = rooms();
    state.activities.rooms[1].lines[0].text = "Round 4 of 5".to_owned();
    let profiling = shell.tree.profiling_handle();
    let drawn = common::page::renders(&profiling, || {
        shell.model.apply(state);
        shell.pass();
    });
    let drawn: Vec<_> = drawn.iter().map(|one| one.component).collect();
    assert_eq!(drawn.len(), 1, "{drawn:?}");
    assert!(drawn[0].ends_with("RoomActivities"), "{drawn:?}");
}

/// Longer than its line, or of letters that are higher: it is cut, and nothing
/// under it moves.
#[test]
fn no_word_of_a_plugin_is_higher_than_its_line() {
    let mut shell = Harness::with(rooms());
    let below = shell.bounds("room-3");
    let heights = |shell: &Harness, text: &str| -> Vec<f32> {
        let texts = nodes(&shell.tree).into_iter().filter(|node| node.is_text());
        let of_line = texts.filter(|node| node.text.as_deref() == Some(text));
        of_line.map(|node| node.rect.h).collect()
    };
    let one_line = vec![heights(&shell, "Round 3 of 5")[0]; 2];
    let hostile = [
        "W".repeat(128),
        "W ".repeat(64),
        "\u{301}".repeat(128),
        "\u{fdfd}".repeat(128),
        "\u{5d0}b \u{645}".repeat(32),
        "\u{10ffff}".repeat(128),
    ];
    for text in hostile {
        let mut state = rooms();
        for room in &mut state.activities.rooms {
            room.lines[0].text.clone_from(&text);
        }
        let mut rows = activity_rows_of_every_kind();
        for row in &mut rows {
            row.name.clone_from(&text);
            row.line.clone_from(&text);
        }
        let mut with_menu = state.clone();
        with_menu.activities.menu = menu(rows).activities.menu;
        shell.model.apply(state);
        shell.pass();
        assert_eq!(shell.bounds("room-3"), below, "{text:?}");
        let line = shell.bounds(&of(POKER));
        assert!(close(line.3, 28.0));
        assert_eq!(heights(&shell, &text), one_line, "{text:?}");
        let panel = shell.bounds("left-panel");
        assert!(line.0 + line.2 <= panel.0 + panel.2);

        shell.model.apply(with_menu);
        shell.pass();
        let (x, y, width, height) = shell.bounds("activity-menu");
        for row in ["activity-row-42", "activity-row-org.example.poker"] {
            let row = shell.bounds(row);
            assert!(close(row.3, 60.0), "{text:?}: {row:?}");
            assert!(row.0 >= x && row.0 + row.2 <= x + width);
            assert!(row.1 >= y && row.1 + row.3 <= y + height);
        }
        let start = shell.bounds("activity-row-org.example.checkers-start");
        assert!(close(start.2, 68.0) && close(start.3, 32.0), "{text:?}");
    }
}

/// A line opens its page where it can be opened, by a press and by Enter, and has
/// a menu for whoever may end it. Where there is neither it is no stop.
#[test]
fn a_line_opens_its_page_and_has_a_menu_for_whoever_may_end_it() {
    let mut state = rooms();
    state.activities.rooms[0].lines[1].can_open = false;
    let (mut shell, asked) = listening(state);
    for button in [MouseButton::Left, MouseButton::Right] {
        shell.press(&of(MUSIC), 0.5, button);
        assert_eq!(activities(&asked), []);
    }
    let pages = [ActivityCommand::Open(POKER)];
    shell.press(&of(POKER), 0.5, MouseButton::Left);
    assert_eq!(activities(&asked), pages);
    let opens = [ActivityCommand::OpenLineMenu(POKER)];
    shell.press(&of(POKER), 0.5, MouseButton::Right);
    assert_eq!(activities(&asked), opens);
    for (key, shift) in [("ContextMenu", false), ("F10", true)] {
        put(&mut shell, &of(POKER));
        shell.keys(key, shift);
        assert_eq!(activities(&asked), opens, "{key}");
    }
    shell.key("Enter");
    assert_eq!(activities(&asked), pages);

    put(&mut shell, "room-1");
    let mut stops = Vec::new();
    for _ in 0..8 {
        shell.key("ArrowDown");
        stops.extend(shell.focused());
    }
    assert!(stops.contains(&of(POKER)), "{stops:?}");
    assert!(!stops.contains(&of(MUSIC)), "{stops:?}");
}

#[test]
fn the_menu_of_a_line_ends_it_for_everybody() {
    let mut shell = Harness::with(rooms());
    put(&mut shell, &of(POKER));
    shell.key("ContextMenu");
    assert_eq!(shell.model.snapshot().activities.line_menu, Some(POKER));
    let menu = shell.bounds("activity-line-menu");
    assert!(close(menu.2, 244.0) && close(menu.3, 46.0), "{menu:?}");
    assert!(focus_is_in(&shell, "activity-line-menu"));
    shell.key("Escape");
    assert!(!shell.exists("activity-line-menu"));
    assert_eq!(shell.model.snapshot().activities.line_menu, None);
    assert_eq!(shell.focused(), Some(of(POKER)));

    shell.right_click(&of(WORD_DUEL));
    shell.right_click(&of(POKER));
    assert_eq!(shell.model.snapshot().activities.line_menu, Some(POKER));
    shell.key("Escape");
    put(&mut shell, &of(POKER));
    shell.key("ContextMenu");
    shell.key("Enter");
    shell.pass();
    assert!(!shell.exists("activity-line-menu"));
    // The question starts on the way out, for it cannot be taken back.
    assert_eq!(shell.focused().as_deref(), Some("prompt-cancel"));
    shell.click("prompt-accept");
    assert!(!shell.exists(&of(POKER)));
    assert!(shell.exists(&of(MUSIC)));
}

/// A2.
#[test]
fn the_button_is_there_where_something_is_offered() {
    let mut shell = Harness::room();
    assert!(!shell.exists("room-activities"));
    let mut shell = {
        shell.model.apply(rooms());
        shell.pass();
        shell
    };
    let button = shell.bounds("room-activities");
    assert!(close(button.3, 34.0), "{button:?}");
    let chat = shell.bounds("room-chat");
    assert!(button.0 + button.2 <= chat.0, "before its neighbours");

    shell.click("room-activities");
    assert!(shell.exists("activity-menu"));
    let popups = shell.model.snapshot().layers();
    assert!(format!("{popups:?}").contains(&format!("{:?}", Popup::ActivityMenu)));
    assert!(shell.has_class("room-activities", "on"));
    shell.click("room-activities");
    assert!(!shell.exists("activity-menu"), "it closes what it opened");
    assert!(!shell.has_class("room-activities", "on"));
    shell.click("room-activities");
    shell.click("member-search-input");
    assert!(!shell.exists("activity-menu"));
}

/// One press for one thing, as with every other menu: it closes what is open
/// and does what it is on.
#[test]
fn a_press_beside_a_menu_closes_it_and_does_what_it_is_on() {
    let opens: [fn(&mut Harness); 2] = [
        |shell| shell.click("room-activities"),
        |shell| shell.right_click(&of(POKER)),
    ];
    for open in opens {
        let opened = || {
            let mut shell = Harness::with(rooms());
            open(&mut shell);
            assert_eq!(shell.model.snapshot().layers().len(), 1);
            shell
        };
        let mut shell = opened();
        shell.click("switch-settings");
        let state = shell.model.snapshot();
        assert_eq!(state.switcher.view, View::Settings);
        assert!(
            !state
                .layers()
                .iter()
                .any(|layer| matches!(layer, Layer::Popup(_)))
        );

        let mut shell = opened();
        shell.press("title-bar", 0.7, MouseButton::Right);
        assert!(shell.model.snapshot().layers().is_empty());

        let mut shell = opened();
        shell.right_click("room-2");
        let state = shell.model.snapshot();
        assert!(state.channel_menu.is_some());
        assert_eq!(state.layers().len(), 1);
    }
}

#[test]
fn the_menu_is_as_high_as_six_rows_and_never_higher_than_the_canvas() {
    for (rows, shown) in [
        (activity_rows(), 4.0),
        (many_activity_rows().into_iter().take(6).collect(), 6.0),
        (many_activity_rows(), 6.0),
    ] {
        let count = rows.len();
        let mut shell = Harness::with(menu(rows));
        let menu = shell.bounds("activity-menu");
        assert!(close(menu.2, 380.0), "{menu:?}");
        let first = shell.bounds("activity-row-42");
        let under = menu.1 + menu.3 - first.1;
        assert!(close(under, shown * 60.0 + 8.0), "{count}: {under}");
        assert_eq!(shell.exists("activity-rows"), count > 6, "{count}");
    }
    // The least window has room for six; a lower one holds the rule.
    for height in [420, WINDOW_MIN_HEIGHT, 720] {
        let state = menu(many_activity_rows());
        let size = (WINDOW_MIN_WIDTH, height);
        let mut shell = Harness::on_model_in(ShellModel::new(state), false, size);
        let menu = shell.bounds("activity-menu");
        let stage = shell.bounds("room");
        let head = shell.bounds("room-header");
        let canvas = stage.3 - head.3;
        assert!(menu.3 <= canvas - 24.0 + 0.01, "{height}: {menu:?}");
        assert!(menu.1 + menu.3 <= height as f32);
        assert!(menu.0 >= 0.0 && menu.0 + menu.2 <= size.0 as f32);
    }
}

/// A2, A3: the button is where something can be started or opened, and it asks for
/// that in the channel whose menu it is.
#[test]
fn only_what_can_be_started_or_opened_has_a_button() {
    let rows = activity_rows_of_every_kind();
    let (mut shell, asked) = listening(menu(rows.clone()));
    for row in rows {
        let id = match row.activity {
            Some(activity) => format!("activity-row-{activity}"),
            None => format!("activity-row-{}", row.plugin),
        };
        let button = format!("{id}-start");
        let line = shell.text(&format!("{id}-line"));
        assert_eq!(line, row.line);
        match row.standing {
            ActivityStanding::CanStart | ActivityStanding::Failed => {
                shell.click(&button);
                let start = ActivityCommand::Start {
                    party: NIGHT_SHIFT,
                    room: ROOM_GENERAL,
                    plugin: row.plugin,
                };
                assert_eq!(activities(&asked), [start]);
            }
            ActivityStanding::Starting => {
                shell.click(&button);
                assert_eq!(activities(&asked), [], "it waits");
            }
            ActivityStanding::Runs => {
                assert!(!shell.exists(&button), "{id}");
                let open = format!("{id}-open");
                let place = shell.bounds(&open);
                assert!(close(place.2, 68.0) && close(place.3, 32.0), "{place:?}");
                shell.click(&open);
                assert_eq!(activities(&asked), [ActivityCommand::Open(MUSIC)]);
            }
            ActivityStanding::CannotStart => {
                assert!(!shell.exists(&button), "{id}");
                shell.click(&id);
                assert_eq!(activities(&asked), [], "{id}");
            }
        }
    }
    assert!(shell.exists("activity-menu"), "it stays open");
}

/// A7: whoever started it by a key is still in the menu, whatever came of it.
#[test]
fn the_keyboard_stays_in_the_menu_while_it_starts() {
    let button = "activity-row-org.example.quiz-night-start";
    let mut shell = Harness::with(rooms());
    put(&mut shell, "room-activities");
    shell.key("Enter");
    assert!(focus_is_in(&shell, "activity-menu"));
    put(&mut shell, button);
    shell.key("Enter");
    let state = shell.model.snapshot();
    let rows = &state.activities.menu.as_ref().expect("open").rows;
    assert_eq!(rows[2].standing, ActivityStanding::Starting);
    assert_eq!(shell.focused().as_deref(), Some(button));

    // It runs: its row has no button any more.
    let mut runs = state.clone();
    let rows = &mut runs.activities.menu.as_mut().expect("open").rows;
    rows[2].standing = ActivityStanding::Runs;
    rows[2].activity = Some(50);
    shell.model.apply(runs);
    shell.pass();
    assert!(
        focus_is_in(&shell, "activity-menu"),
        "{:?}",
        shell.focused()
    );
    shell.key("Escape");
    assert!(!shell.exists("activity-menu"));
    assert_eq!(shell.focused().as_deref(), Some("room-activities"));
}

/// Once the rows do not all show, the keyboard reaches each of them, also where
/// there is nothing to press; where they do it stays on the button.
#[test]
fn the_keyboard_reaches_every_row_of_a_long_menu() {
    let cannot = |row: ActivityRow| ActivityRow {
        standing: ActivityStanding::CannotStart,
        can_open: false,
        ..row
    };
    let many: Vec<ActivityRow> = many_activity_rows().into_iter().map(cannot).collect();
    let few = many[..4].to_vec();
    let opens = |rows: Vec<ActivityRow>| {
        let handler = Arc::new(move |model: &ShellModel, _| {
            let mut state = model.snapshot();
            state.activities.menu = menu(rows.clone()).activities.menu;
            model.apply(state);
        });
        let model = ShellModel::with_handler(rooms(), handler);
        let mut shell = Harness::on_model(model, false);
        put(&mut shell, "room-activities");
        shell.key("Enter");
        assert!(shell.exists("activity-menu"));
        shell
    };
    let mut shell = opens(many);
    assert_eq!(shell.focused().as_deref(), Some("activity-row-42"));
    shell.key("End");
    let last = "activity-row-org.example.game-30";
    assert_eq!(shell.focused().as_deref(), Some(last));
    let (row, menu) = (shell.bounds(last), shell.bounds("activity-menu"));
    assert!(row.1 + row.3 <= menu.1 + menu.3, "it is in view");
    shell.key("Escape");
    assert!(!shell.exists("activity-menu"));
    assert_eq!(shell.focused().as_deref(), Some("room-activities"));

    let mut shell = opens(few);
    shell.key("ArrowDown");
    assert_eq!(shell.focused().as_deref(), Some("room-activities"));
    shell.key("Escape");
    assert!(!shell.exists("activity-menu"));
}

/// The names a screen reader reads.
#[cfg(feature = "mcp")]
#[test]
fn what_is_read_aloud_says_where_it_runs() {
    let mut shell = Harness::with(menu(activity_rows()));
    let mut read = |id: &str| {
        let element = shell.tree.get_element_by_id_mut(id);
        element.expect("it is there").description("a11y_name")
    };
    assert_eq!(
        read(&of(WORD_DUEL)).as_deref(),
        Some("Round 3 of 5, activity in Late night")
    );
    assert_eq!(
        read("activity-row-org.example.word-duel-start").as_deref(),
        Some("Start Word Duel")
    );
    assert_eq!(read("activity-row-42-open").as_deref(), Some("Open Music"));
}

/// The picture of the plugin takes the place of the sign.
#[test]
fn a_line_has_the_picture_of_its_plugin() {
    let mut state = rooms();
    let png = include_bytes!("../src/fixtures/still-16x9.png");
    let mut with = line(MUSIC, "Night Drive", false);
    with.picture = Some(Picture::from_bytes(png.as_slice()));
    state.activities.rooms[0].lines[1] = with;
    let mut shell = Harness::with(state);
    let signs = |shell: &mut Harness, id: &str| {
        let (x, top, _, height) = shell.bounds(id);
        let quads = shell.quads().into_iter();
        let of_line = quads.filter(|quad| quad.x >= x && (top..top + height).contains(&quad.y));
        let signs = of_line.filter(|quad| matches!(quad.content, QuadContent::Svg { .. }));
        signs.filter(|quad| close(quad.width, 16.0)).count()
    };
    assert_eq!(signs(&mut shell, &of(POKER)), 1);
    assert_eq!(signs(&mut shell, &of(MUSIC)), 0);
}

/// A6: what the window says of somebody else is read aloud when there is time
/// for it, and breaks into nothing.
#[cfg(feature = "mcp")]
#[test]
fn a_notice_is_read_aloud_politely() {
    for text in ["Sara ended Poker.", &"Sara ended Poker. ".repeat(8)] {
        let mut state = rooms();
        state.toasts.push(parties_ui::model::Toast {
            id: 7,
            kind: parties_ui::model::ToastKind::Done,
            text: text.to_owned(),
        });
        let mut shell = Harness::with(state);
        let words = shell.tree.get_element_by_id_mut("toast-7-text");
        let live = words.expect("a notice").description("a11y_live");
        assert_eq!(live.as_deref(), Some("polite"));
    }
}
