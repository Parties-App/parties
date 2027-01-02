//! The page of an activity in the middle of the room, as the window draws it: the
//! frame around it, what stands in its place while nothing of it runs, and how a
//! press reaches what the plugin drew.

mod common;

use std::{
    sync::{Arc, Mutex},
    time::Instant,
};

use common::{Harness, close};
use parties_plugin_api::page::{Action, Weight};
use parties_ui::{
    Command, ShellModel,
    commands::ActivityCommand,
    components::plugin_page::{PageBoard, PageGiven, PageTurns},
    fixtures::{
        Pictures,
        activities::POKER,
        activities::pages::{
            glass_activity_page, glass_activity_page_and_strip, glass_activity_trust, page_stands,
        },
        glass_notices,
        plugin_pages::Thing,
    },
    model::{PageNumber, PageOffer, PageStands, ShellState},
    theme::metrics::{WINDOW_MIN_HEIGHT, WINDOW_MIN_WIDTH},
};

const SMALL: (u32, u32) = (WINDOW_MIN_WIDTH, WINDOW_MIN_HEIGHT);
const LARGE: (u32, u32) = (1440, 900);

fn page(stands: PageStands) -> ShellState {
    glass_activity_page(&Pictures::none(), stands)
}

/// The stand with this short name.
fn stand(name: &str) -> PageStands {
    let mut all = page_stands().into_iter();
    all.find(|(its, _)| *its == name).expect("a stand").1
}

fn number(shell: &Harness) -> PageNumber {
    let page = shell.model.snapshot().activities.page;
    page.expect("a page").number
}

/// A window that writes down what it is asked about activities and does none of
/// it.
fn listening(state: ShellState, size: (u32, u32)) -> (Harness, Arc<Mutex<Vec<ActivityCommand>>>) {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let log = asked.clone();
    let handler = move |_: &ShellModel, command| {
        if let Command::Activities(command) = command {
            log.lock().unwrap().push(command);
        }
    };
    let model = ShellModel::with_handler(state, Arc::new(handler));
    (Harness::on_model_in(model, false, size), asked)
}

fn taken<T>(from: &Mutex<Vec<T>>) -> Vec<T> {
    std::mem::take(&mut *from.lock().unwrap())
}

/// A page with a button and a field, and what it is told.
fn drawn(shell: &mut Harness) -> Arc<Mutex<Vec<Action>>> {
    let root = Thing::column("root").filling().holding([
        Thing::button("go", Weight::Primary, "Go"),
        Thing::field("say", "Say", ""),
    ]);
    drawn_as(shell, root)
}

/// The same of any page.
fn drawn_as(shell: &mut Harness, root: Thing) -> Arc<Mutex<Vec<Action>>> {
    let acted = Arc::new(Mutex::new(Vec::new()));
    let log = acted.clone();
    // The time of its turns stands still: all is drawn at once.
    let now = Instant::now();
    let given = PageGiven {
        time: Arc::new(|| Some(1)),
        texts: Arc::new(parties_ui::fixtures::plugin_pages::Told::default()),
        touch: false,
        acts: Arc::new(move |action| {
            log.lock().unwrap().push(action);
            true
        }),
    };
    let board = PageBoard::among(given, &PageTurns::by(move || now));
    board.show(&root.page());
    shell.model.set_page_board(Some((number(shell), board)));
    shell.pass();
    shell.pass();
    acted
}

/// The page alone has the whole canvas, and the bar lies over what the plugin has:
/// 688 by 448 of it in the smallest window, without the lines around it.
#[test]
fn a_page_alone_has_the_canvas() {
    for (size, closed) in [(SMALL, (688.0, 492.0)), (LARGE, (1108.0, 752.0))] {
        for members in [true, false] {
            let mut state = page(stand("ready"));
            state.members_panel_open = members;
            let mut shell = Harness::on_model_in(ShellModel::new(state), false, size);
            let (stage, head) = (shell.bounds("room"), shell.bounds("room-header"));
            let frame = shell.bounds("activity-page");
            assert!(close(frame.0 - stage.0, 16.0), "{frame:?} in {stage:?}");
            assert!(close(frame.2, stage.2 - 32.0), "{frame:?} in {stage:?}");
            let top = head.1 + head.3 + 16.0;
            assert!((frame.1 - top).abs() <= 1.0, "{frame:?} under {head:?}");
            if !members {
                assert!((frame.2 - closed.0).abs() <= 1.0, "{frame:?}");
                assert!((frame.3 - closed.1).abs() <= 1.0, "{frame:?}");
            }
            let (bar, content) = (
                shell.bounds("activity-page-bar"),
                shell.bounds("activity-page-content"),
            );
            assert!(close(bar.3, 44.0), "{bar:?}");
            assert!(content.1 >= bar.1 + bar.3, "the page is under its bar");
            assert!(content.1 + content.3 <= frame.1 + frame.3);
            assert!(!shell.exists("stream-strip"));
        }
    }
}

/// How large it is is told to whoever runs the page, to the pixel, and again when
/// the window is another size.
#[test]
fn the_plugin_hears_how_large_its_page_is() {
    for size in [SMALL, LARGE] {
        let mut shell = Harness::on_model_in(ShellModel::new(page(stand("ready"))), false, size);
        let look = shell.model.page_look_signal().get_untracked();
        let look = look.expect("it is laid out");
        let content = shell.bounds("activity-page-content");
        assert!(
            (look.place.0 - content.2).abs() <= 1.0,
            "{look:?} {content:?}"
        );
        assert!(
            (look.place.1 - content.3).abs() <= 1.0,
            "{look:?} {content:?}"
        );
        assert!(look.still, "the harness has little motion");
    }
}

#[test]
fn the_streams_of_the_room_lie_in_a_strip_under_the_page() {
    for streams in [1, 2, 5] {
        let state = glass_activity_page_and_strip(&Pictures::none(), streams);
        let mut shell = Harness::with(state);
        let (frame, strip) = (shell.bounds("activity-page"), shell.bounds("stream-strip"));
        assert!(close(strip.3, 116.0), "{strip:?}");
        assert!(
            close(strip.1 - frame.1 - frame.3, 12.0),
            "{frame:?} {strip:?}"
        );
    }
    // Every stream has a tile there, also the only one.
    let state = glass_activity_page_and_strip(&Pictures::none(), 1);
    let mut shell = Harness::with(state);
    let tiles = common::strip::tiles(&mut shell);
    assert!(tiles[0].starts_with("strip-stream-"), "{tiles:?}");
    shell.click(&tiles[0]);
    let now = shell.model.snapshot();
    assert_eq!(now.watching.on_canvas().count(), 1, "a press watches it");
    assert!(!shell.exists("activity-page"), "in the place of the page");
    assert!(now.activities.page.is_some_and(|page| !page.on_canvas));
    shell.click(&format!("activity-{}", POKER.id));
    assert!(shell.exists("activity-page"), "its line leads back");
}

/// The bar says everything from 640 on, and below a menu does.
#[test]
fn the_bar_has_who_started_it_and_both_ways_out() {
    let ended = [ActivityCommand::End(POKER)];
    let (mut shell, asked) = listening(page(PageStands::Open), LARGE);
    assert_eq!(shell.text("activity-page-name"), "Poker");
    assert_eq!(shell.text("activity-page-who"), "Started by tuxick");
    assert!(!shell.exists("activity-page-more"));
    shell.click("activity-page-end");
    assert_eq!(taken(&asked), ended);
    let (end, close_it) = (
        shell.bounds("activity-page-end"),
        shell.bounds("activity-page-close"),
    );
    assert!(
        close_it.0 - end.0 - end.2 >= 8.0,
        "never next to each other"
    );
    shell.click("activity-page-close");
    assert_eq!(taken(&asked), [ActivityCommand::Close(number(&shell))]);

    let narrow = Harness::on_model_in(ShellModel::new(page(PageStands::Open)), false, SMALL);
    let mut shell = narrow;
    assert!(
        shell.bounds("activity-page").2 < 640.0,
        "beside the members"
    );
    assert!(!shell.exists("activity-page-who") && !shell.exists("activity-page-end"));
    shell.click("activity-page-more");
    assert!(shell.model.snapshot().activities.page_menu);
    assert!(shell.exists("activity-page-menu"));
    shell.click("activity-page-more");
    assert!(
        !shell.exists("activity-page-menu"),
        "it closes what it opened"
    );
    shell.click("activity-page-more");
    shell.click("activity-page-end");
    assert!(shell.exists("prompt-accept"), "it asks first");
    shell.key("Escape");
    shell.click("activity-page-close");
    assert!(!shell.exists("activity-page"));
}

/// A menu that has no button any more is not left open behind nothing.
#[test]
fn the_menu_goes_when_the_bar_has_room() {
    let model = ShellModel::new(page(PageStands::Open));
    let mut shell = Harness::on_model_in(model, false, SMALL);
    shell.click("activity-page-more");
    assert!(shell.model.snapshot().activities.page_menu);
    shell.tree.resize(LARGE.0, LARGE.1);
    shell.pass();
    shell.pass();
    assert!(!shell.exists("activity-page-menu"));
    assert!(!shell.model.snapshot().activities.page_menu);
    shell.key("Escape");
    assert!(!shell.exists("activity-page"), "Escape is for the page");
}

#[test]
fn who_may_not_end_it_is_offered_nothing_of_it() {
    for size in [SMALL, LARGE] {
        let mut state = page(PageStands::Open);
        state.activities.page.as_mut().expect("a page").can_end = false;
        let mut shell = Harness::on_model_in(ShellModel::new(state), false, size);
        if size == SMALL {
            shell.click("activity-page-more");
            assert!(shell.exists("activity-page-menu"));
        }
        assert!(!shell.exists("activity-page-end"));
    }
}

/// What the frame says, and what each button asks for, once for a press.
#[test]
fn every_end_has_its_words_and_its_button() {
    for (name, stands) in page_stands() {
        let PageStands::Over(notice) = stands.clone() else {
            continue;
        };
        for size in [SMALL, LARGE] {
            let (mut shell, asked) = listening(page(stands.clone()), size);
            let number = number(&shell);
            assert_eq!(shell.text("activity-page-title"), notice.title, "{name}");
            assert_eq!(shell.exists("activity-page-text"), !notice.text.is_empty());
            if shell.exists("activity-page-text") {
                let text = shell.bounds("activity-page-text");
                assert!(text.2 <= 440.0, "{name}: {text:?}");
            }
            let closes = matches!(notice.offers, PageOffer::Close | PageOffer::OpenAnyway);
            assert_eq!(shell.exists("activity-page-leave"), closes, "{name}");
            if closes {
                shell.click("activity-page-leave");
                assert_eq!(taken(&asked), [ActivityCommand::Close(number)], "{name}");
            }
            assert_eq!(shell.exists("activity-page-again"), notice.offers.opens());
            if notice.offers.opens() {
                shell.click("activity-page-again");
                let again = ActivityCommand::OpenAgain {
                    page: number,
                    anyway: notice.offers == PageOffer::OpenAnyway,
                };
                assert_eq!(taken(&asked), [again], "{name}");
            }
            assert!(!shell.exists("activity-page-progress"), "{name}");
        }
    }
}

#[test]
fn the_bar_of_what_is_made_ready_is_as_long_as_it_is_far() {
    let mut shell = Harness::with(page(stand("ready")));
    assert_eq!(shell.text("activity-page-title"), "Getting Poker ready");
    let line = shell.bounds("activity-page-progress");
    assert!(close(line.2, 200.0), "{line:?}");
    let parts = shell.quads();
    let filled = parts
        .iter()
        .any(|quad| close(quad.width, 200.0 * 0.42) && close(quad.height, 3.0) && quad.y >= line.1);
    assert!(filled, "42 % of it");
    shell.model.apply(page(stand("waits")));
    shell.pass();
    assert!(!shell.exists("activity-page-progress"));
    // For the first moment nothing is said.
    let mut shell = Harness::with(page(PageStands::Opening));
    assert!(shell.exists("activity-page") && !shell.exists("activity-page-title"));
}

/// A question that came after a key was pressed takes the keyboard, on the way
/// out.
#[test]
fn the_question_after_an_unexpected_end_starts_on_the_way_out() {
    for by_key in [true, false] {
        let mut shell = Harness::with(page(PageStands::Opening));
        let line = format!("activity-{}", POKER.id);
        if by_key {
            let element = shell.tree.get_element_by_id_mut(&line);
            element.expect("its line").focus();
            shell.pass();
            shell.key("Enter");
        } else {
            shell.click(&line);
        }
        let mut state = shell.model.snapshot();
        state.activities.page.as_mut().expect("a page").stands = stand("again");
        shell.model.apply(state);
        shell.pass();
        shell.pass();
        let on_the_way_out = shell.focused().as_deref() == Some("activity-page-leave");
        assert_eq!(on_the_way_out, by_key, "{:?}", shell.focused());
        shell.click("activity-page-again");
        let page = shell.model.snapshot().activities.page.expect("it is open");
        assert_eq!(page.stands, PageStands::Open);
    }
}

#[test]
fn a_press_and_a_letter_reach_the_plugin_and_escape_does_not() {
    let mut shell = Harness::with(page(PageStands::Open));
    let acted = drawn(&mut shell);
    shell.click("page:go");
    assert_eq!(taken(&acted).len(), 1, "one press is one");
    shell.click("page:say");
    shell.key("a");
    let told = taken(&acted);
    assert_eq!(told, [Action::Typed("say".to_owned(), "a".to_owned())]);
    shell.key("Escape");
    assert!(!shell.exists("activity-page"), "it leads to the tiles");
    assert!(shell.model.snapshot().activities.page.is_some());
    assert_eq!(taken(&acted), [], "the plugin hears nothing of it");
}

/// How the page of this window stands from now on.
fn stands(shell: &mut Harness, stands: PageStands) {
    let mut state = shell.model.snapshot();
    state.activities.page.as_mut().expect("a page").stands = stands;
    shell.model.apply(state);
    shell.pass();
    shell.pass();
}

fn focus(shell: &mut Harness, id: &str) {
    let element = shell.tree.get_element_by_id_mut(id);
    element.expect("it is there").focus();
    shell.pass();
}

/// Nobody hears of what is done on a page whose party is away: neither a press
/// reaches it, nor a letter into the field the user was writing in, nor Tab.
#[test]
fn a_page_without_its_party_takes_nothing() {
    let mut shell = Harness::with(page(PageStands::Open));
    let acted = drawn(&mut shell);
    shell.click("page:say");
    shell.key("a");
    assert_eq!(taken(&acted).len(), 1);

    stands(&mut shell, PageStands::Lost);
    for key in ["b", "Enter", "Space"] {
        shell.key(key);
    }
    let at = shell.bounds("page:go");
    shell.click_at((at.0 + at.2 / 2.0, at.1 + at.3 / 2.0));
    focus(&mut shell, "activity-page-close");
    shell.key("Tab");
    let next = shell.focused().expect("something has it");
    assert!(!next.contains("page:"), "{next}");
    shell.key("Enter");
    assert_eq!(taken(&acted), []);

    let (mut shell, acted) = (Harness::with(page(PageStands::Lost)), acted);
    let again = drawn(&mut shell);
    stands(&mut shell, PageStands::Open);
    shell.click("page:go");
    assert_eq!((taken(&acted), taken(&again).len()), (vec![], 1));
    focus(&mut shell, "activity-page-close");
    shell.key("Tab");
    assert_eq!(shell.focused().as_deref(), Some("page:go"));
}

/// The button that was pressed by a key goes with what it did, and so does the
/// field of a page that is over. Tab goes on in the bar over it, and no key that
/// is pressed meanwhile does anything.
#[test]
fn the_keyboard_stays_with_the_page_when_what_had_it_is_gone() {
    let asks = || {
        let mut shell = Harness::with(page(PageStands::Open));
        drawn(&mut shell);
        shell.click("page:say");
        stands(&mut shell, stand("silent"));
        shell
    };
    let mut shells = vec![("a field", asks())];
    for name in ["silent", "not-sent", "updated", "again"] {
        let mut shell = Harness::with(page(stand(name)));
        focus(&mut shell, "activity-page-again");
        shell.key("Enter");
        shell.pass();
        assert!(!shell.exists("activity-page-again"), "{name}");
        shells.push((name, shell));
    }
    for (name, mut shell) in shells {
        let before = shell.model.snapshot().activities.page;
        assert_eq!(shell.focused().as_deref(), Some("activity-page"), "{name}");
        for key in ["Enter", "Space"] {
            shell.key(key);
        }
        assert_eq!(shell.model.snapshot().activities.page, before, "{name}");
        shell.key("Tab");
        let next = shell.focused().expect("something has it");
        assert_eq!(next, "activity-page-end", "{name}");
    }
}

/// Who has the keyboard in the bar keeps it, whatever becomes of the page, and who
/// presses by hand is given none.
#[test]
fn a_page_takes_the_keyboard_from_nothing_else() {
    let bar = [
        (LARGE, "activity-page-close"),
        (LARGE, "activity-page-end"),
        (SMALL, "activity-page-close"),
        (SMALL, "activity-page-more"),
    ];
    for (size, id) in bar {
        let model = ShellModel::new(page(PageStands::Open));
        let mut shell = Harness::on_model_in(model, false, size);
        drawn(&mut shell);
        focus(&mut shell, id);
        for now in [stand("silent"), PageStands::Opening, PageStands::Lost] {
            stands(&mut shell, now.clone());
            assert_eq!(shell.focused().as_deref(), Some(id), "{now:?}");
        }
    }
    let mut shell = Harness::with(page(stand("silent")));
    shell.click("activity-page-again");
    shell.pass();
    assert_eq!(shell.focused(), None);
}

/// What the client lays over a page is over it: a press on it is not one on the
/// page, which is one button from edge to edge here. The card
/// that asks for a key lies in the side panel and never over it.
#[test]
fn nothing_over_the_page_lets_a_press_through() {
    let middle =
        |bounds: (f32, f32, f32, f32)| (bounds.0 + bounds.2 / 2.0, bounds.1 + bounds.3 / 2.0);
    let cases: [(&str, ShellState, Option<&str>, &str); 3] = [
        (
            "a dialog",
            page(PageStands::Open),
            Some("activity-page-end"),
            "prompt-title",
        ),
        (
            "a menu",
            page(PageStands::Open),
            Some("room-activities"),
            "activity-menu",
        ),
        ("a notice", with_a_notice(), None, "toast-3"),
    ];
    for (what, state, opened_by, pressed) in cases {
        let mut shell = Harness::with(state);
        let acted = drawn_as(
            &mut shell,
            Thing::button("go", Weight::Primary, "Go")
                .filling()
                .reaching(),
        );
        shell.click("page:go");
        assert_eq!(taken(&acted).len(), 1, "{what}");
        if let Some(by) = opened_by {
            shell.click(by);
        }
        let (at, page) = (shell.bounds(pressed), shell.bounds("page:go"));
        let at = middle(at);
        let is_over =
            (page.0..page.0 + page.2).contains(&at.0) && (page.1..page.1 + page.3).contains(&at.1);
        assert!(is_over, "{what} lies over the page: {at:?} in {page:?}");
        shell.click_at(at);
        assert_eq!(taken(&acted), [], "{what}");
    }
}

fn with_a_notice() -> ShellState {
    let mut state = page(PageStands::Open);
    state.toasts = glass_notices(&Pictures::none()).toasts;
    state
}

/// What a page is in order: the bar first, then what the plugin drew, then the
/// rest of the window.
#[test]
fn tab_goes_from_the_bar_into_the_page_and_out() {
    let mut shell = Harness::with(page(PageStands::Open));
    drawn(&mut shell);
    let element = shell.tree.get_element_by_id_mut("activity-page-close");
    element.expect("the cross").focus();
    shell.pass();
    let mut stops = Vec::new();
    for _ in 0..3 {
        shell.key("Tab");
        stops.extend(shell.focused());
    }
    assert_eq!(stops[..2], ["page:go", "in page:say-field"], "{stops:?}");
    assert!(
        !stops[2].contains("say") && !stops[2].contains("go"),
        "{stops:?}"
    );
}

#[test]
fn the_question_of_trust_says_who_made_it_and_opens_by_its_button() {
    let state = glass_activity_trust(&Pictures::none(), "Example Games");
    let mut shell = Harness::with(state);
    let body = shell.text("prompt-body");
    assert!(
        body.contains("made by Example Games") && !body.contains('\n'),
        "{body}"
    );
    assert!(shell.text("prompt-added").starts_with("You are asked once"));
    assert!(!shell.exists("activity-page"));
    shell.click("prompt-accept");
    assert!(!shell.exists("prompt-accept") && shell.exists("activity-page"));
}

/// However long the name of the maker is, the dialog has room for it.
#[test]
fn the_longest_name_of_a_maker_has_its_place() {
    for maker in ["W".repeat(64), "Example Games ".repeat(5)[..64].to_owned()] {
        let state = glass_activity_trust(&Pictures::none(), &maker);
        let mut shell = Harness::on_model_in(ShellModel::new(state), false, SMALL);
        let (body, added) = (shell.bounds("prompt-body"), shell.bounds("prompt-added"));
        let buttons = shell.bounds("prompt-accept");
        assert!(body.1 + body.3 <= added.1, "{body:?} {added:?}");
        assert!(added.1 + added.3 <= buttons.1, "{added:?} {buttons:?}");
        assert!(buttons.1 + buttons.3 + 20.0 <= SMALL.1 as f32);
        let dialog = shell.bounds("prompt");
        let under = dialog.1 + dialog.3 - buttons.1 - buttons.3;
        assert!(close(under, 24.0), "{dialog:?} {buttons:?}");
    }
}

/// The names a screen reader reads.
#[cfg(feature = "mcp")]
#[test]
fn what_is_read_aloud_names_the_page_and_its_buttons() {
    let mut shell = Harness::with(page(stand("again")));
    let mut says = |id: &str, what: &str| {
        let element = shell.tree.get_element_by_id_mut(id);
        element.expect("it is there").description(what)
    };
    for (id, name) in [
        ("activity-page", "Poker, activity started by tuxick"),
        ("activity-page-close", "Close Poker"),
        ("activity-page-leave", "Close Poker"),
        ("activity-page-again", "Open Poker anyway"),
        (
            "activity-41",
            "4 at the table, Nadia to play, activity in General",
        ),
        ("activity-page-words", "Open Poker again?"),
    ] {
        assert_eq!(says(id, "a11y_name").as_deref(), Some(name));
    }
    assert_eq!(
        says("activity-page-words", "a11y_live").as_deref(),
        Some("polite")
    );
}
