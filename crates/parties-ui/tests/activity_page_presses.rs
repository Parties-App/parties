//! What the page of an activity does not hear: the second half of a press that the
//! client had at a place where the page is by then. The plugin may have any button
//! there, and so has the page of these tests.

mod activity_frame;
mod common;

use std::sync::{Arc, Mutex};

use activity_frame::{LARGE, SMALL, drawn_as, stands, taken};
use common::{
    Harness,
    canvas::{Bounds, ended, exactly, opened_with, resize, send},
    presses::{press_here, tap},
    strip::later,
};
use parties_plugin_api::page::{Action, Weight};
use parties_ui::{
    Command,
    fixtures::{Pictures, activities::pages::glass_activity_page_beside, plugin_pages::Thing},
    model::{PageStands, StreamName, StreamSource, UserId},
};

const STREAM: StreamName = (UserId(2), StreamSource::Screen);
const PAGE: &str = "activity-page";
const CONTENT: &str = "activity-page-content";

type Told = Arc<Mutex<Vec<Action>>>;

/// A page that is buttons all over, beside one picture. Where there is no room for
/// both the picture was opened last.
fn beside(size: (u32, u32)) -> (Harness, Told) {
    let mut state = glass_activity_page_beside(&Pictures::none(), (2, 1));
    state.members_panel_open = false;
    let mut shell = opened_with(state, &[(1920, 1080)], size);
    let row = |at: u32| {
        let button = |place: u32| {
            let key = format!("go{at}-{place}");
            Thing::button(key, Weight::Primary, "Go").sized(200.0, 32.0)
        };
        Thing::row(format!("row{at}")).holding((0..6).map(button))
    };
    let page = Thing::column("root").filling().holding((0..24).map(row));
    let told = drawn_as(&mut shell, page);
    send(&mut shell, Command::AddStream(STREAM));
    send(&mut shell, Command::WatchStream(STREAM.0, STREAM.1));
    assert_eq!(shell.exists(PAGE), size == LARGE);
    (shell, told)
}

fn middle((x, y, width, height): Bounds) -> (f32, f32) {
    (x + width / 2.0, y + height / 2.0)
}

fn is_on(place: Bounds, at: (f32, f32)) -> bool {
    let (x, y, width, height) = place;
    (x..x + width).contains(&at.0) && (y..y + height).contains(&at.1)
}

/// The page is at this place and hears nothing of what follows the press that brought
/// it there, however often. Later, and each time from then on, it does.
fn hears_only_later(shell: &mut Harness, told: &Told, at: (f32, f32)) {
    assert!(is_on(exactly(shell, CONTENT), at), "{at:?}");
    for _ in 0..3 {
        press_here(shell, at);
        assert_eq!(taken(told), [], "{at:?}");
    }
    later(shell);
    for _ in 0..2 {
        press_here(shell, at);
        assert!(matches!(taken(told)[..], [Action::Pressed(_)]), "{at:?}");
    }
}

#[test]
fn a_page_that_grows_under_stop_watching_hears_no_second_press() {
    for size in [LARGE, SMALL] {
        let (mut shell, told) = beside(size);
        shell.over_stream();
        let at = middle(shell.bounds("stream-back"));
        shell.move_to(at);
        press_here(&mut shell, at);
        assert!(shell.model.canvas().is_empty(), "{size:?}");
        hears_only_later(&mut shell, &told, at);
    }
}

/// Elsewhere on the page every press is meant for it, and in the same place one of a
/// pointer that was away meanwhile.
#[test]
fn only_the_place_of_the_press_is_kept_from_the_page() {
    for comes_back in [false, true] {
        let (mut shell, told) = beside(LARGE);
        shell.over_stream();
        let at = middle(shell.bounds("stream-back"));
        let elsewhere = (at.0 + 90.0, at.1 - 90.0);
        shell.move_to(at);
        press_here(&mut shell, at);
        if comes_back {
            shell.move_to(elsewhere);
            shell.move_to(at);
            press_here(&mut shell, at);
        } else {
            // The pointer is not heard of in between.
            press_here(&mut shell, elsewhere);
        }
        assert!(
            matches!(taken(&told)[..], [Action::Pressed(_)]),
            "{comes_back}"
        );
    }
}

/// Two taps never land on one spot, and a finger is nowhere between them.
#[test]
fn the_second_tap_of_a_finger_is_kept_from_the_page_as_well() {
    let (mut shell, told) = beside(LARGE);
    let (x, y, ..) = shell.bounds("stream-view");
    tap(&mut shell, (x + 200.0, y + 100.0));
    let at = middle(shell.bounds("stream-back"));
    tap(&mut shell, at);
    assert!(shell.model.canvas().is_empty());
    tap(&mut shell, (at.0 + 8.0, at.1 - 8.0));
    assert_eq!(taken(&told), []);
    tap(&mut shell, (at.0 + 120.0, at.1 - 90.0));
    assert!(matches!(taken(&told)[..], [Action::Pressed(_)]));
}

/// A press beside a dialog closes it, and the page under it is pressed by the next one.
#[test]
fn a_page_that_lay_under_a_dialog_hears_no_second_press() {
    let (mut shell, told) = beside(LARGE);
    send(&mut shell, Command::LeaveStream(STREAM));
    send(&mut shell, Command::JoinWithCode);
    assert!(shell.exists("dialog-scrim"));
    let (x, y, _, height) = exactly(&mut shell, CONTENT);
    let at = (x + 40.0, y + height / 2.0);
    shell.move_to(at);
    press_here(&mut shell, at);
    assert!(!shell.exists("dialog-scrim"));
    hears_only_later(&mut shell, &told, at);
}

/// The window is smaller then, and elsewhere: the pointer rests in another place of it.
#[test]
fn a_page_behind_the_whole_screen_hears_no_second_press() {
    for (by_picture, is_told_of_a_move) in [(false, false), (false, true), (true, false)] {
        let (mut shell, told) = beside(LARGE);
        let in_window = middle(exactly(&mut shell, CONTENT));
        send(&mut shell, Command::SetFullscreen(Some(STREAM.into())));
        resize(&mut shell, (2560, 1440));
        shell.over_stream();
        let on_screen = if by_picture {
            (1500.0, 700.0)
        } else {
            middle(shell.bounds("stream-fullscreen"))
        };
        shell.move_to(on_screen);
        press_here(&mut shell, on_screen);
        if by_picture {
            press_here(&mut shell, on_screen);
        }
        assert_eq!(shell.model.snapshot().watching.full_screen, None);
        assert_eq!(taken(&told), []);
        let corner = (on_screen.0 - in_window.0, on_screen.1 - in_window.1);
        let corner = (corner.0.round() as i32, corner.1.round() as i32);
        shell.tree.set_window_position(corner.0, corner.1);
        resize(&mut shell, LARGE);
        if is_told_of_a_move {
            shell.move_to(in_window);
        }
        hears_only_later(&mut shell, &told, in_window);
    }
}

/// Who goes on pressing while the party is away, or while the plugin starts again, means
/// the page: it is under the pointer the whole time. The button there hears the first
/// press it can, however soon that comes: no time passes here between the two.
#[test]
fn a_press_on_a_page_that_takes_none_costs_no_later_one() {
    const KEY: &str = "go4-0";
    for now in [PageStands::Lost, PageStands::StartingAgain] {
        let (mut shell, told) = beside(LARGE);
        let at = middle(exactly(&mut shell, &format!("page:{KEY}")));
        shell.move_to(at);
        stands(&mut shell, now.clone());
        press_here(&mut shell, at);
        assert_eq!(taken(&told), [], "{now:?}");
        stands(&mut shell, PageStands::Open);
        press_here(&mut shell, at);
        let pressed = [Action::Pressed(KEY.to_owned())];
        assert_eq!(taken(&told), pressed, "{now:?}");
    }
}

/// Nobody pressed anything: what the pointer is over is there to be pressed at once.
#[test]
fn a_page_that_grows_by_itself_hears_every_press() {
    let (mut shell, told) = beside(LARGE);
    shell.over_stream();
    let at = middle(shell.bounds("stream-back"));
    shell.move_to(at);
    let state = ended(&shell, STREAM);
    shell.model.apply(state);
    shell.pass();
    shell.pass();
    press_here(&mut shell, at);
    assert!(matches!(taken(&told)[..], [Action::Pressed(_)]));
}
