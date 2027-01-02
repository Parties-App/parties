//! The page of an activity on the whole screen: it and its bar are all the window
//! draws, what the client says lies over it, and the keyboard and the presses are where
//! they were on the way there and back.
//!
//! Making the window as large as its screen is the shell's part, as for a stream.

mod activity_frame;
mod common;

use std::sync::{Arc, Mutex};

use activity_frame::{LARGE, SMALL, drawn, drawn_as, focus, number, stands, taken};
use common::{
    Harness,
    canvas::{Bounds, exactly, opened_in, opened_with, resize, send},
    presses::press_here,
    strip::later,
};
use parties_plugin_api::page::{Action, Weight};
use parties_ui::{
    Command,
    fixtures::{
        Pictures,
        activities::pages::{glass_activity_page, glass_activity_page_beside, page_stands},
        glass_notices,
        plugin_pages::Thing,
    },
    model::{PageStands, ShellState, StreamName, StreamSource, UserId, WholeScreen},
};

const STREAM: StreamName = (UserId(2), StreamSource::Screen);
const MONITOR: (u32, u32) = (2560, 1440);
const PAGE: &str = "activity-page";
const CONTENT: &str = "activity-page-content";
const BUTTON: &str = "activity-page-screen";
/// The bar and the line under it.
const BAR: f32 = 45.0;

/// What the window draws around the page.
const WINDOWED: [&str; 4] = ["title-bar", "left-panel", "room-panel", "room-header"];

type Told = Arc<Mutex<Vec<Action>>>;

fn alone(size: (u32, u32)) -> Harness {
    opened(
        glass_activity_page(&Pictures::none(), PageStands::Open),
        size,
    )
}

fn opened(mut state: ShellState, size: (u32, u32)) -> Harness {
    state.members_panel_open = false;
    opened_with(state, &[(1920, 1080)], size)
}

fn fills(shell: &Harness) -> bool {
    let page = shell.model.snapshot().activities.page;
    page.is_some_and(|page| page.full_screen)
}

/// The command as the MCP interface sends it: nobody pressed anything.
fn fill(shell: &mut Harness) {
    let page = WholeScreen::Page(number(shell));
    send(shell, Command::SetFullscreen(Some(page)));
    resize(shell, MONITOR);
    assert!(fills(shell));
}

/// The button, by the mouse, and the system makes the window as large as it is to be.
fn press_button(shell: &mut Harness, then: (u32, u32)) -> (f32, f32) {
    let at = middle(exactly(shell, BUTTON));
    shell.move_to(at);
    press_here(shell, at);
    resize(shell, then);
    at
}

fn middle((x, y, width, height): Bounds) -> (f32, f32) {
    (x + width / 2.0, y + height / 2.0)
}

/// Buttons all over the page.
fn buttons() -> Thing {
    let row = |at: u32| {
        let button = |place: u32| {
            let key = format!("go{at}-{place}");
            Thing::button(key, Weight::Primary, "Go").sized(200.0, 32.0)
        };
        Thing::row(format!("row{at}")).holding((0..12).map(button))
    };
    Thing::column("root").filling().holding((0..40).map(row))
}

fn hears(shell: &mut Harness, told: &Told, at: (f32, f32)) -> bool {
    press_here(shell, at);
    matches!(taken(told)[..], [Action::Pressed(_)])
}

#[test]
fn the_page_and_its_bar_are_all_the_window_draws() {
    for size in [LARGE, SMALL] {
        let mut shell = alone(size);
        drawn(&mut shell);
        let in_window = exactly(&mut shell, PAGE);
        press_button(&mut shell, MONITOR);
        assert!(fills(&shell), "{size:?}");
        let (width, height) = (MONITOR.0 as f32, MONITOR.1 as f32);
        assert_eq!(exactly(&mut shell, PAGE), (0.0, 0.0, width, height));
        let content = exactly(&mut shell, CONTENT);
        assert_eq!(content, (0.0, BAR, width, height - BAR));
        assert!(shell.exists("page:go"), "{size:?}");
        for id in WINDOWED {
            assert!(!shell.exists(id), "{id} on the whole screen");
        }

        press_button(&mut shell, size);
        assert!(!fills(&shell), "{size:?}");
        assert_eq!(exactly(&mut shell, PAGE), in_window, "{size:?}");
        assert!(shell.exists("page:go"), "{size:?}");
        for id in WINDOWED {
            assert!(shell.exists(id), "{id} in the window");
        }
        // It is open: it did not go by leaving the whole screen.
        assert!(shell.model.snapshot().activities.page.is_some());
    }
}

/// It is the page that was there, in another place: it does not come in a second time.
#[test]
fn the_page_is_there_at_once() {
    let mut state = glass_activity_page(&Pictures::none(), PageStands::Open);
    state.members_panel_open = false;
    let mut shell = opened_in(true, state, &[(1920, 1080)], LARGE);
    drawn(&mut shell);
    shell.settle();
    for fills in [true, false] {
        let page = WholeScreen::Page(number(&shell));
        send(&mut shell, Command::SetFullscreen(fills.then_some(page)));
        shell.advance(40);
        let quads = shell.quads();
        let on_its_way = quads.iter().filter(|quad| quad.transform.a != 1.0).count();
        assert_eq!(on_its_way, 0, "{fills}");
    }
}

/// One button in one place, by what a press of it does.
#[cfg(feature = "mcp")]
#[test]
fn the_button_says_where_it_leads() {
    let called = |shell: &mut Harness| {
        let button = shell.tree.get_element_by_id_mut(BUTTON);
        button.and_then(|button| button.description("a11y_name"))
    };
    for size in [LARGE, SMALL] {
        let mut shell = alone(size);
        assert_eq!(called(&mut shell).as_deref(), Some("Whole screen"));
        let button = exactly(&mut shell, BUTTON);
        let close = exactly(&mut shell, "activity-page-close");
        assert_eq!((button.2, button.3), (32.0, 32.0));
        assert!(button.0 + button.2 <= close.0, "{button:?} {close:?}");
        press_button(&mut shell, MONITOR);
        let back = called(&mut shell);
        assert_eq!(back.as_deref(), Some("Leave the whole screen"));
    }
}

/// A page that is over has nothing to show there, and says in the window what it has to.
#[test]
fn only_a_page_that_runs_has_the_button() {
    for (name, now) in page_stands() {
        let is_over = matches!(now, PageStands::Over(_));
        let mut shell = opened(glass_activity_page(&Pictures::none(), now), LARGE);
        assert_eq!(shell.exists(BUTTON), !is_over, "{name}");
    }
}

/// From the button to the button, as a key or the mouse had it.
#[test]
fn the_keyboard_is_on_the_button_that_leads_back() {
    for by_key in [true, false] {
        let mut shell = alone(LARGE);
        drawn(&mut shell);
        for then in [MONITOR, LARGE] {
            if by_key {
                if then == MONITOR {
                    focus(&mut shell, "activity-page-end");
                    shell.keys("Tab", true);
                }
                assert_eq!(shell.focused().as_deref(), Some(BUTTON));
                shell.key("Enter");
                resize(&mut shell, then);
            } else {
                press_button(&mut shell, then);
            }
            assert_eq!(fills(&shell), then == MONITOR);
            let has = shell.focused();
            assert_eq!(has.as_deref() == Some(BUTTON), by_key, "{has:?}");
            assert_eq!(shell.ringed(), by_key);
        }
    }
}

/// Who is typing types on, at the letter where they were, whoever makes the page large.
/// Escape in the field is the client's: it leaves the whole screen and not the page.
#[test]
fn a_field_keeps_the_keyboard_on_the_way_there_and_back() {
    let mut shell = alone(LARGE);
    let acted = drawn(&mut shell);
    shell.click("page:say");
    for key in ["a", "b", "ArrowLeft"] {
        shell.key(key);
    }
    taken(&acted);
    fill(&mut shell);
    assert_eq!(shell.focused().as_deref(), Some("in page:say-field"));
    shell.key("c");
    shell.key("Escape");
    resize(&mut shell, LARGE);
    assert!(!fills(&shell));
    assert!(
        shell
            .model
            .snapshot()
            .activities
            .page
            .is_some_and(|page| page.on_canvas)
    );
    assert_eq!(shell.focused().as_deref(), Some("in page:say-field"));
    shell.key("d");
    let typed = |text: &str| Action::Typed("say".to_owned(), text.to_owned());
    assert_eq!(taken(&acted), [typed("acb"), typed("acdb")]);
}

/// So does a button of the page that was reached by Tab, with its ring.
#[test]
fn a_button_keeps_the_keyboard_too() {
    let mut shell = alone(LARGE);
    drawn(&mut shell);
    focus(&mut shell, "activity-page-close");
    shell.key("Tab");
    assert_eq!(shell.focused().as_deref(), Some("page:go"));
    fill(&mut shell);
    for _ in 0..2 {
        assert_eq!(shell.focused().as_deref(), Some("page:go"));
        assert!(shell.ringed());
        send(&mut shell, Command::SetFullscreen(None));
        resize(&mut shell, LARGE);
    }
}

/// A page whose party is away keeps what had the keyboard for later, in the other place
/// as in this one.
#[test]
fn a_field_has_the_keyboard_back_where_the_page_is_by_then() {
    let mut shell = alone(LARGE);
    drawn(&mut shell);
    shell.click("page:say");
    stands(&mut shell, PageStands::Lost);
    fill(&mut shell);
    assert_eq!(shell.focused().as_deref(), Some(PAGE));
    stands(&mut shell, PageStands::Open);
    assert_eq!(shell.focused().as_deref(), Some("in page:say-field"));
}

/// The same where the party goes away as the page changes its place, in one turn.
#[test]
fn a_field_has_the_keyboard_back_when_both_came_at_once() {
    let mut shell = alone(LARGE);
    drawn(&mut shell);
    shell.click("page:say");
    let mut state = shell.model.snapshot();
    let page = state.activities.page.as_mut().expect("a page");
    (page.full_screen, page.stands) = (true, PageStands::Lost);
    shell.model.apply(state);
    shell.pass();
    resize(&mut shell, MONITOR);
    assert_eq!(shell.focused().as_deref(), Some(PAGE));
    stands(&mut shell, PageStands::Open);
    assert_eq!(shell.focused().as_deref(), Some("in page:say-field"));
}

/// Who looks elsewhere has the keyboard elsewhere, and the page takes it from nobody as it
/// comes back.
#[test]
fn the_keyboard_is_taken_from_nobody_later() {
    let mut shell = alone(LARGE);
    drawn(&mut shell);
    shell.click("page:say");
    fill(&mut shell);
    send(&mut shell, Command::ShowChat);
    resize(&mut shell, LARGE);
    assert!(!fills(&shell) && !shell.exists(PAGE));
    send(&mut shell, Command::ShowRoom);
    assert!(shell.exists(PAGE));
    assert_eq!(shell.focused(), None);
}

/// The next press comes before the system has made the window large, and after: all of
/// them are the plugin's, for nobody pressed anything of the client.
#[test]
fn no_press_on_the_page_is_lost_on_the_way() {
    let mut shell = alone(LARGE);
    let told = drawn_as(&mut shell, buttons());
    let at = middle(exactly(&mut shell, CONTENT));
    shell.move_to(at);
    for fills in [true, false] {
        assert!(hears(&mut shell, &told, at));
        let page = WholeScreen::Page(number(&shell));
        let to = fills.then_some(page);
        send(&mut shell, Command::SetFullscreen(to));
        assert!(hears(&mut shell, &told, at), "before the system, {fills}");
        resize(&mut shell, if fills { MONITOR } else { LARGE });
        assert!(hears(&mut shell, &told, at), "after it, {fills}");
    }
}

/// Twice on "Whole screen": the page is under the pointer by then, and any button of it
/// may be.
#[test]
fn the_page_hears_no_second_press_of_the_button() {
    let mut shell = alone(LARGE);
    let told = drawn_as(&mut shell, buttons());
    let at = press_button(&mut shell, MONITOR);
    assert!(at.1 > BAR, "the page is there: {at:?}");
    for _ in 0..3 {
        assert!(!hears(&mut shell, &told, at));
    }
    assert!(
        hears(&mut shell, &told, (at.0 - 90.0, at.1 + 90.0)),
        "elsewhere"
    );
    later(&mut shell);
    assert!(hears(&mut shell, &told, at));
}

/// The bar is at the edge of the monitor, and so are the buttons of a window that fills
/// it: twice on the cross closes the page and not Parties.
#[test]
fn twice_on_the_cross_presses_nothing_of_the_window() {
    for id in ["activity-page-close", BUTTON] {
        let mut shell = alone(LARGE);
        drawn(&mut shell);
        fill(&mut shell);
        let at = middle(exactly(&mut shell, id));
        shell.move_to(at);
        press_here(&mut shell, at);
        // The window filled the monitor before too.
        assert!(!fills(&shell) && shell.exists("title-bar"), "{id}");
        let covered = |shell: &mut Harness| {
            shell.pass();
            shell.exists("press-shield")
        };
        assert!(covered(&mut shell), "{id}");
        later(&mut shell);
        assert!(!covered(&mut shell), "{id}");
    }
}

/// A question, a notice and a dialog lie over the page, and the first Escape is about
/// what is over it.
#[test]
fn what_the_client_says_lies_over_the_page() {
    let mut shell = alone(LARGE);
    let told = drawn_as(&mut shell, buttons());
    fill(&mut shell);
    send(&mut shell, Command::JoinWithCode);
    assert!(shell.exists("dialog-scrim") && fills(&shell));
    let content = exactly(&mut shell, CONTENT);
    assert!(!hears(&mut shell, &told, (content.0 + 40.0, 700.0)));
    send(&mut shell, Command::JoinWithCode);
    shell.key("Escape");
    shell.pass();
    assert!(!shell.exists("dialog-scrim") && fills(&shell));
    let mut state = shell.model.snapshot();
    state.toasts = glass_notices(&Pictures::none()).toasts;
    shell.model.apply(state);
    shell.pass();
    shell.pass();
    let notice = middle(exactly(&mut shell, "toast-3"));
    assert!(!hears(&mut shell, &told, notice), "a notice lies over it");
    shell.key("Escape");
    assert!(!fills(&shell) && shell.exists(PAGE));
}

/// The table waits for its party where it is, under the bar that leads back.
#[test]
fn a_page_without_its_party_waits_on_the_whole_screen() {
    let mut shell = alone(LARGE);
    let told = drawn_as(&mut shell, buttons());
    fill(&mut shell);
    let at = middle(exactly(&mut shell, CONTENT));
    for now in [PageStands::Lost, PageStands::StartingAgain] {
        stands(&mut shell, now.clone());
        assert!(fills(&shell), "{now:?}");
        assert!(!hears(&mut shell, &told, at), "{now:?}");
        // It brought nothing under the pointer: the next is the plugin's.
        stands(&mut shell, PageStands::Open);
        assert!(hears(&mut shell, &told, at), "{now:?}");
    }
    stands(&mut shell, PageStands::Lost);
    press_button(&mut shell, LARGE);
    assert!(!fills(&shell));
}

/// A stream asks for it after the page, and the page after the stream.
#[test]
fn the_page_and_a_stream_take_it_from_each_other() {
    let mut shell = opened(glass_activity_page_beside(&Pictures::none(), (2, 1)), LARGE);
    drawn(&mut shell);
    fill(&mut shell);
    assert!(!shell.exists("stream-view"));
    send(&mut shell, Command::SetFullscreen(Some(STREAM.into())));
    assert!(!fills(&shell) && !shell.exists(PAGE));
    let (width, height) = (MONITOR.0 as f32, MONITOR.1 as f32);
    assert_eq!(shell.bounds("stream-view"), (0.0, 0.0, width, height));
    fill(&mut shell);
    assert_eq!(shell.model.snapshot().watching.full_screen, None);
    send(&mut shell, Command::SetFullscreen(None));
    resize(&mut shell, LARGE);
    assert!(shell.exists(PAGE) && shell.exists("stream-view"));
}
