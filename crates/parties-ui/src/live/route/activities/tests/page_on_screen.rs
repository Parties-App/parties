//! The page of an activity on the whole screen: who has it, what takes it, and what of
//! the room is received behind it.

use super::page::{reconnecting, trust, trusting};
use super::page_beside::{FIRST, SECOND, THIRD, beside, watch};
use super::*;
use crate::live::route::{
    diagnostics_in_view, full_screen, shown_streams, stream_wishes, wanted_stills,
};
use crate::live::testing::in_lobby;
use crate::live::view::{PageEnd, PageStage};
use crate::model::{CenterView, Layer, PageStands, StreamName, WholeScreen};
use parties_core::{ConnectionState, PluginPageEnd, ShareKind as VideoKind};

/// What has the whole screen.
#[derive(Debug, PartialEq, Eq)]
enum Has {
    Nothing,
    Page,
    Stream(StreamName),
}

impl Window {
    fn fill_with_page(&mut self) {
        let page = self.number();
        self.go(Command::SetFullscreen(Some(WholeScreen::Page(page))));
    }

    fn on_screen(&self) -> Has {
        let state = self.state();
        let page = state.activities.page_on_screen().is_some();
        let stream = state.watching.full_screen;
        // The window of the system follows what is drawn.
        let fills = full_screen(&self.view, &self.sources);
        assert_eq!(fills, page || stream.is_some());
        assert_eq!(state.layers().contains(&Layer::Fullscreen), fills);
        match stream {
            Some(stream) => {
                assert!(!page, "two have it");
                Has::Stream(stream)
            }
            None if page => Has::Page,
            None => Has::Nothing,
        }
    }
}

/// The page beside two streams, and the whole screen is the page's.
fn on_screen() -> Window {
    let mut window = beside();
    window.fill_with_page();
    assert_eq!(window.on_screen(), Has::Page);
    window
}

type Press = (&'static str, fn(&mut Window), Has);

/// Who asks last has it, and a press for the one takes it from the other.
#[test]
fn one_has_the_whole_screen_and_who_asks_last() {
    let fills = |stream: StreamName| Command::SetFullscreen(Some(stream.into()));
    let presses: [Press; 9] = [
        ("the page", |_| {}, Has::Page),
        (
            "a stream",
            |it| it.go(Command::SetFullscreen(Some(SECOND.into()))),
            Has::Stream(SECOND),
        ),
        (
            "the page after a stream",
            |it| {
                it.go(Command::SetFullscreen(Some(FIRST.into())));
                it.fill_with_page();
            },
            Has::Page,
        ),
        ("watch", |it| it.go(watch(THIRD)), Has::Nothing),
        ("add", |it| it.go(Command::AddStream(THIRD)), Has::Nothing),
        ("its line", |it| it.open_page(1), Has::Nothing),
        (
            "another page",
            |it| {
                it.party(|party| {
                    run(
                        party,
                        vec![
                            activity(1, POKER, LOBBY, JONAS),
                            activity(3, MUSIC, LOBBY, JONAS),
                        ],
                    );
                });
                it.open_page(3);
            },
            Has::Nothing,
        ),
        (
            "stop watching is for no one",
            |it| it.go(Command::LeaveStream(FIRST)),
            Has::Page,
        ),
        (
            "a stream that is not there",
            |it| it.go(Command::SetFullscreen(Some(THIRD.into()))),
            Has::Page,
        ),
    ];
    for (press, does, has) in presses {
        let mut window = on_screen();
        does(&mut window);
        assert_eq!(window.on_screen(), has, "{press}");
    }

    // What takes it where there is room for one is what is drawn there then.
    for (press, page) in [(watch(FIRST), false), (Command::SetFullscreen(None), true)] {
        let mut window = beside();
        window.has_room(false);
        window.go(fills(FIRST));
        window.fill_with_page();
        window.go(press.clone());
        assert_eq!(window.receives().0, page, "{press:?}");
    }
}

/// The page stays open and is in the window again, with the streams beside it.
#[test]
fn what_leaves_the_whole_screen_leaves_the_page() {
    let ways = [
        Command::SetFullscreen(None),
        Command::GoBack,
        Command::GoForward,
    ];
    for leaves in ways {
        let mut window = beside();
        // There is a place to go to either way.
        let way = [Command::ShowChat, Command::ShowRoom, watch(THIRD)];
        for press in way.into_iter().chain([Command::GoBack]) {
            window.go(press);
            window.notes_the_place();
        }
        window.fill_with_page();
        window.go(leaves.clone());
        assert_eq!(window.on_screen(), Has::Nothing, "{leaves:?}");
        assert_eq!(
            (window.in_front(), window.watches()),
            (Some(1), vec![21, 22]),
            "{leaves:?}"
        );
        assert_eq!(window.view.center, CenterView::Room);
        assert_eq!(window.receives(), (true, 2), "{leaves:?}");
    }
}

/// What takes the page away, and how it comes back.
type Away = (&'static str, fn(&mut Window), fn(&mut Window));

/// Nothing is left on the whole screen where the page is not any more, and it does not
/// come back to it by itself.
#[test]
fn whatever_takes_the_page_away_gives_the_window_back() {
    let ways: [Away; 10] = [
        (
            "it is over",
            |it| it.page_is(PageStage::Over(PageEnd::Page(PluginPageEnd::NoAnswer))),
            |it| it.open_page(1),
        ),
        (
            "the activity ended",
            |it| {
                it.party(|party| run(party, Vec::new()));
                it.page_is(PageStage::Over(PageEnd::Page(PluginPageEnd::ActivityEnded)));
            },
            |_| {},
        ),
        (
            "it is closed",
            |it| {
                let page = it.number();
                it.press(ActivityCommand::Close(page));
            },
            |it| it.open_page(1),
        ),
        (
            "the channel in its block",
            |it| it.go(Command::ShowRoom),
            |it| it.open_page(1),
        ),
        (
            "they are taken to another channel",
            |it| it.is_in(STUDIO),
            |it| it.is_in(LOBBY),
        ),
        (
            "the chat",
            |it| it.go(Command::ShowChat),
            |it| it.go(Command::ShowRoom),
        ),
        (
            "Home",
            |it| it.go(Command::ShowView(View::Home)),
            |it| it.go(Command::ShowView(View::Party(PartyId(1)))),
        ),
        (
            "Settings",
            |it| it.go(Command::ShowView(View::Settings)),
            |it| it.go(Command::ShowView(View::Party(PartyId(1)))),
        ),
        (
            "they leave",
            |it| it.go(Command::LeaveRoom),
            |it| it.is_in(LOBBY),
        ),
        (
            "the party is gone",
            |it| {
                it.sources.sessions.clear();
                it.finish(Vec::new());
            },
            |_| {},
        ),
    ];
    for (why, goes, returns) in ways {
        let mut window = on_screen();
        goes(&mut window);
        assert_eq!(window.on_screen(), Has::Nothing, "{why}");
        returns(&mut window);
        assert_eq!(window.on_screen(), Has::Nothing, "{why}, and back");
    }
}

/// It says it on its frame in the window, where the streams are beside it again.
#[test]
fn a_page_that_is_over_is_read_in_the_window() {
    let mut window = on_screen();
    window.page_is(PageStage::Over(PageEnd::Page(PluginPageEnd::NoAnswer)));
    let page = window.page().expect("it says what became of it");
    assert!(page.on_canvas && matches!(page.stands, PageStands::Over(_)));
    assert_eq!(window.receives().1, 2);
    // Nor has it anything for the whole screen.
    window.fill_with_page();
    assert_eq!(window.on_screen(), Has::Nothing);
}

/// The table waits for the connection where it is, also in the moment in which the party
/// is there again and does not have the user in the channel yet.
#[test]
fn a_lost_connection_leaves_the_page_where_it_is() {
    let mut window = on_screen();
    window.page_is(PageStage::Open);
    window.party(|party| {
        party.connection = reconnecting();
        party.voice.channel_id = Some(LOBBY);
    });
    assert_eq!(window.on_screen(), Has::Page);
    assert_eq!(window.page().expect("it stays").stands, PageStands::Lost);
    window.party(|party| {
        party.connection = ConnectionState::Connected;
        people(party, &[(71, JONAS, LOBBY)]);
    });
    assert_eq!(window.on_screen(), Has::Page);
    assert!(window.wish().is_some_and(|wish| wish.seen));
    // The first Escape is about the whole screen then too, and nothing is pasted into
    // the chat that is behind it.
    assert_eq!(window.state().layers().first(), Some(&Layer::Fullscreen));
    assert!(!window.state().on_chat());
    window.is_in(LOBBY);
    assert_eq!(window.on_screen(), Has::Page);
    assert_eq!(window.page().expect("it stays").stands, PageStands::Open);
}

/// Nobody sees the room behind the page: none of its pictures is asked for, and the
/// sound of every stream goes on. The stream in a window of its own is beside it on the
/// monitor.
#[test]
fn what_is_behind_the_page_is_not_received() {
    let mut window = beside();
    window.go(Command::PopOutStream(SECOND));
    assert_eq!(window.receives(), (true, 2));
    window.fill_with_page();
    assert_eq!(window.receives(), (true, 1));
    let wishes = stream_wishes(&window.view, &window.sources);
    let pictures: Vec<_> = wishes.iter().map(|wish| wish.pictures).collect();
    assert_eq!(pictures, [false, true], "the one apart");
    window.go(Command::SetFullscreen(None));
    assert_eq!(window.receives(), (true, 2));
}

/// Nor is anything else of the room made for nobody: the stills of its tiles, the numbers
/// of a stream, and the picture of what the user shares.
#[test]
fn what_else_the_room_shows_is_not_made_behind_the_page() {
    let mut window = beside();
    window.go(Command::SetStreamDiagnostics(FIRST, true));
    let made = |window: &Window| {
        let (view, sources) = (&window.view, &window.sources);
        let stills = wanted_stills(view, sources).len();
        (stills, diagnostics_in_view(view, sources).streams)
    };
    assert_eq!(made(&window), (3, true));
    window.fill_with_page();
    assert_eq!(made(&window), (0, false));

    let mut window = trusting();
    window.party(|party| in_lobby(party, vec![(VideoKind::Screen, 7)], Vec::new()));
    window.open_page(1);
    let own = |window: &Window| shown_streams(&window.view, &window.sources).len();
    assert_eq!(own(&window), 1);
    window.fill_with_page();
    assert_eq!(own(&window), 0);
}

/// A window too narrow for both draws the page there all the same.
#[test]
fn the_whole_screen_asks_for_no_room_on_the_canvas() {
    let mut window = beside();
    window.has_room(false);
    window.go(watch(FIRST));
    assert_eq!(window.receives(), (false, 1));
    window.fill_with_page();
    assert_eq!(window.receives(), (true, 0));
    window.go(Command::SetFullscreen(None));
    assert_eq!(window.receives(), (true, 0), "it was pressed last");
}

/// A late press for the page before changes nothing, and neither does one where its
/// channel is not what they look at.
#[test]
fn only_the_page_they_look_at_can_have_it() {
    let mut window = trusting();
    trust(&mut window, &[POKER, MUSIC]);
    window.open_page(1);
    let before = window.number();
    let page = window.number();
    window.press(ActivityCommand::Close(page));
    window.open_page(1);
    window.go(Command::SetFullscreen(Some(WholeScreen::Page(before))));
    assert_eq!(window.on_screen(), Has::Nothing);
    window.go(Command::ShowChat);
    window.fill_with_page();
    assert_eq!(window.on_screen(), Has::Nothing);
    window.go(Command::ShowRoom);
    assert_eq!(window.on_screen(), Has::Nothing);
}
