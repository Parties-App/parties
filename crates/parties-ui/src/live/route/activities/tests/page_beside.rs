//! A page and the streams that are watched, on one canvas: what each press does to
//! the two, and what is drawn of them where there is room for one.

use super::page::{asking, trust, trusting};
use super::*;
use crate::live::route::{canvas_drawn, stream_wishes, wanted_stills};
use crate::live::view::{PageEnd, PageStage};
use crate::model::{CanvasDrawn, StreamName, StreamSource, UserId};
use parties_core::{PluginPageEnd, ShareKind};

pub const FIRST: StreamName = (UserId(21), StreamSource::Screen);
pub const SECOND: StreamName = (UserId(22), StreamSource::Screen);
pub const THIRD: StreamName = (UserId(23), StreamSource::Screen);

pub const fn watch((owner, source): StreamName) -> Command {
    Command::WatchStream(owner, source)
}

/// The page of 1, and two of the three streams beside it.
pub fn beside() -> Window {
    let mut window = trusting();
    window.streams(3);
    window.go(watch(FIRST));
    window.go(Command::AddStream(SECOND));
    window.open_page(1);
    assert_eq!(
        (window.in_front(), window.watches()),
        (Some(1), vec![21, 22])
    );
    window
}

impl Window {
    /// The window has room for both on its canvas, or for one.
    pub fn has_room(&mut self, holds_both: bool) {
        let drawn = CanvasDrawn {
            holds_both,
            ..CanvasDrawn::default()
        };
        canvas_drawn(&mut self.view, drawn);
        self.finish(Vec::new());
    }

    /// Whether the page is drawn, and how many pictures are received.
    pub fn receives(&self) -> (bool, usize) {
        let seen = self.wish().is_some_and(|wish| wish.seen);
        let wishes = stream_wishes(&self.view, &self.sources);
        // The sound of all of them goes on.
        assert_eq!(wishes.len(), self.watches().len());
        (seen, wishes.iter().filter(|wish| wish.pictures).count())
    }
}

type Press = (&'static str, fn(&mut Window), (Option<u64>, &'static [u64]));

/// The table of `live::view::presses` about the canvas.
const PRESSES: [Press; 14] = [
    ("watch", |it| it.go(watch(THIRD)), (Some(1), &[23])),
    (
        "add",
        |it| it.go(Command::AddStream(THIRD)),
        (Some(1), &[21, 22, 23]),
    ),
    (
        "stop watching",
        |it| it.go(Command::LeaveStream(FIRST)),
        (Some(1), &[22]),
    ),
    (
        "stop watching the last",
        |it| {
            it.go(Command::LeaveStream(FIRST));
            it.go(Command::LeaveStream(SECOND));
        },
        (Some(1), &[]),
    ),
    (
        "close",
        |it| it.press(ActivityCommand::Close(it.number())),
        (None, &[21, 22]),
    ),
    (
        "close what is over",
        |it| {
            it.page_is(PageStage::Over(PageEnd::Page(PluginPageEnd::NoAnswer)));
            assert_eq!(it.in_front(), Some(1), "its frame says why");
            it.press(ActivityCommand::Close(it.number()));
        },
        (None, &[21, 22]),
    ),
    ("escape", |it| it.go(Command::CloseStream), (None, &[])),
    (
        "the channel on show",
        |it| it.go(Command::ShowRoom),
        (None, &[]),
    ),
    (
        "the line of the page",
        |it| it.open_page(1),
        (Some(1), &[21, 22]),
    ),
    (
        "the line after escape",
        |it| {
            it.go(Command::CloseStream);
            it.open_page(1);
        },
        (Some(1), &[]),
    ),
    (
        "a stream after escape",
        |it| {
            it.go(Command::CloseStream);
            it.go(watch(THIRD));
        },
        (None, &[23]),
    ),
    (
        "a window of its own",
        |it| it.go(Command::PopOutStream(FIRST)),
        (Some(1), &[21, 22]),
    ),
    (
        "and back",
        |it| {
            it.go(Command::PopOutStream(FIRST));
            it.go(Command::ReturnStream(FIRST));
        },
        (Some(1), &[21, 22]),
    ),
    (
        "another page",
        |it| {
            it.party(|party| {
                let pages = [
                    activity(1, POKER, LOBBY, JONAS),
                    activity(3, MUSIC, LOBBY, JONAS),
                ];
                run(party, pages.into());
            });
            it.open_page(3);
        },
        (Some(3), &[21, 22]),
    ),
];

#[test]
fn a_press_for_one_leaves_the_other_alone() {
    for (press, does, (page, streams)) in PRESSES {
        // What is drawn changes nothing of what a press does.
        for holds_both in [true, false] {
            let mut window = beside();
            window.has_room(holds_both);
            does(&mut window);
            let found = (window.in_front(), window.watches());
            assert_eq!(found, (page, streams.to_vec()), "{press}, {holds_both}");
        }
    }
}

/// It closes by itself, and the whole canvas is for the streams.
#[test]
fn a_page_that_ends_leaves_the_streams() {
    let mut window = beside();
    window.page_is(PageStage::Over(PageEnd::Page(PluginPageEnd::Closed)));
    assert_eq!((window.page(), window.watches()), (None, vec![21, 22]));
    assert_eq!(window.receives(), (false, 2));
}

#[test]
fn the_streams_end_beside_the_page() {
    let mut window = beside();
    window.streams(0);
    assert_eq!((window.in_front(), window.watches()), (Some(1), vec![]));
}

/// Neither is there behind another party, nor when this one is in front again.
#[test]
fn the_streams_beside_a_page_go_with_their_party() {
    let mut window = beside();
    let other = session(9, 2, party_data("Old Guild"));
    window.sources.sessions.push(other);
    window.go(Command::ShowView(View::Party(PartyId(2))));
    window.go(Command::ShowView(View::Party(PartyId(1))));
    assert!(window.view.watched.is_empty());
    assert!(window.page().is_some(), "it is of the channel they are in");
}

/// What was pressed last is drawn and received where there is room for one, and
/// nothing else is.
#[test]
fn what_was_pressed_last_has_the_room_there_is() {
    type Last = (&'static str, fn(&mut Window), (bool, usize));
    let last: [Last; 9] = [
        ("the page", |_| {}, (true, 0)),
        ("watch", |it| it.go(watch(THIRD)), (false, 1)),
        (
            "watch one that is there",
            |it| it.go(watch(FIRST)),
            (false, 1),
        ),
        ("add", |it| it.go(Command::AddStream(THIRD)), (false, 3)),
        (
            "add where it is full",
            |it| {
                it.streams(10);
                for owner in 21..=30 {
                    it.go(Command::AddStream((UserId(owner), StreamSource::Screen)));
                }
                it.open_page(1);
                it.go(Command::AddStream((UserId(30), StreamSource::Screen)));
            },
            (false, crate::model::MAX_WATCHED),
        ),
        (
            "back from its window",
            |it| {
                it.go(Command::PopOutStream(FIRST));
                it.open_page(1);
                it.go(Command::ReturnStream(FIRST));
            },
            (false, 2),
        ),
        (
            "the page again",
            |it| {
                it.go(watch(THIRD));
                it.open_page(1);
            },
            (true, 0),
        ),
        (
            "stop watching is for no one",
            |it| it.go(Command::LeaveStream(FIRST)),
            (true, 0),
        ),
        (
            "the last stream stops",
            |it| {
                it.go(watch(THIRD));
                it.go(Command::LeaveStream(THIRD));
            },
            (true, 0),
        ),
    ];
    for (which, does, drawn) in last {
        let mut window = beside();
        window.has_room(false);
        does(&mut window);
        assert_eq!(window.receives(), drawn, "{which}");
        // Both are open still, and there once there is room, however often that changes.
        let (page, streams) = (window.in_front(), window.watches().len());
        for holds_both in [true, false, true, false] {
            window.has_room(holds_both);
            let both = (true, streams);
            let expected = if holds_both { both } else { drawn };
            assert_eq!(window.receives(), expected, "{which}, {holds_both}");
            assert_eq!((window.in_front(), window.watches().len()), (page, streams));
        }
    }
}

/// A stream that has the whole screen is over the page, which is drawn nowhere then.
#[test]
fn a_press_for_the_page_gives_the_screen_back() {
    let mut window = beside();
    window.go(Command::SetFullscreen(Some(FIRST.into())));
    assert_eq!(window.receives(), (false, 1));
    window.go(Command::SetFullscreen(None));
    assert_eq!(window.receives(), (true, 2));

    window.go(Command::SetFullscreen(Some(FIRST.into())));
    window.open_page(1);
    assert_eq!(window.state().watching.full_screen, None);
    assert_eq!(window.receives(), (true, 2));
}

/// The way leads back into the channel they are in, where the stream is that they
/// pressed after it.
#[test]
fn a_stream_pressed_on_the_way_back_stays_in_front_of_the_page() {
    for pressed in [false, true] {
        let mut window = trusting();
        window.streams(1);
        window.has_room(false);
        window.open_page(1);
        window.go(Command::JoinRoom(RoomId(STUDIO)));
        window.open_page(1);
        if pressed {
            window.go(watch(FIRST));
        }
        window.is_in(STUDIO);
        window.streams(1);
        for (number, _) in window.joins() {
            window.joined(number, Ok(()));
        }
        window.is_in(LOBBY);
        assert_eq!(window.in_front(), Some(1));
        assert_eq!(window.receives().0, !pressed);
        let last = window.page().is_some_and(|page| page.opened_last);
        assert_eq!(last, !pressed);
    }
}

/// The page is no place: going back and forward takes the streams off and puts them
/// back, and the page stays where it is.
#[test]
fn back_and_forward_lead_over_the_streams_and_leave_the_page() {
    let go = |window: &mut Window, command| {
        window.go(command);
        window.notes_the_place();
        (window.in_front(), window.watches())
    };
    let mut window = trusting();
    window.streams(2);
    window.open_page(1);
    window.notes_the_place();
    assert_eq!(go(&mut window, watch(FIRST)), (Some(1), vec![21]));
    assert_eq!(go(&mut window, watch(SECOND)), (Some(1), vec![22]));
    assert_eq!(go(&mut window, Command::GoBack), (Some(1), vec![21]));
    assert_eq!(go(&mut window, Command::GoBack), (Some(1), vec![]));
    assert_eq!(window.view.center, crate::model::CenterView::Room);
    assert_eq!(go(&mut window, Command::GoForward), (Some(1), vec![21]));
}

/// Nobody pressed a stream: where there is room for one, what was opened last is drawn
/// after the way back as before it.
#[test]
fn back_and_forward_bring_nothing_over_what_was_opened_last() {
    let away = [
        Command::ShowChat,
        Command::ShowView(View::Home),
        Command::ShowView(View::Settings),
    ];
    for away in away {
        for stream_last in [false, true] {
            let mut window = beside();
            window.has_room(false);
            if stream_last {
                window.go(Command::AddStream(THIRD));
            }
            window.notes_the_place();
            let before = (window.receives(), window.watches());
            assert_eq!(before.0.0, !stream_last);
            for command in [
                &away,
                &Command::GoBack,
                &Command::GoForward,
                &Command::GoBack,
            ] {
                window.go(command.clone());
                window.notes_the_place();
                if *command == Command::GoBack {
                    let after = (window.receives(), window.watches());
                    assert_eq!(after, before, "{away:?}, {stream_last}");
                }
            }
        }
    }

    // The streams of another canvas come back behind the page too.
    let mut window = beside();
    window.has_room(false);
    window.notes_the_place();
    window.go(watch(THIRD));
    window.notes_the_place();
    window.open_page(1);
    for (way, streams) in [
        (Command::GoBack, vec![21, 22]),
        (Command::GoForward, vec![23]),
    ] {
        window.go(way);
        window.notes_the_place();
        assert_eq!((window.receives(), window.watches()), ((true, 0), streams));
    }
}

/// What they started opens all the same, whether the streams of the place are on the
/// canvas still or come back.
#[test]
fn going_back_takes_no_start_back() {
    for away in [Command::ShowChat, watch(SECOND)] {
        let mut window = asking();
        trust(&mut window, &[POKER]);
        window.party(|party| run(party, Vec::new()));
        window.streams(2);
        window.go(watch(FIRST));
        window.notes_the_place();
        window.go(away.clone());
        window.notes_the_place();
        if away == Command::ShowChat {
            window.go(Command::ShowRoom);
            window.notes_the_place();
            window.start(POKER);
            window.go(Command::ShowChat);
            window.notes_the_place();
        } else {
            window.start(POKER);
        }
        window.go(Command::GoBack);
        assert_eq!(window.watches(), [21], "{away:?}");
        window.party(|party| run(party, vec![activity(7, POKER, LOBBY, ME)]));
        assert_eq!(window.in_front(), Some(7), "{away:?}");
    }
}

/// It is put away as one in its line, and the notice says it: nobody would read on its
/// frame what ended long ago, once the stream over it stops.
#[test]
fn a_page_that_ends_without_room_is_gone() {
    for has_room in [false, true] {
        for is_heard in [false, true] {
            let mut window = beside();
            window.go(watch(THIRD));
            window.has_room(has_room);
            if is_heard {
                let session = window.sources.sessions[0].key;
                window.outcome(Outcome::ActivityEnded {
                    session,
                    activity: activity(1, POKER, LOBBY, JONAS).into(),
                    by: JONAS,
                });
            } else {
                window.page_is(PageStage::Over(PageEnd::Page(PluginPageEnd::NoAnswer)));
            }
            window.go(Command::LeaveStream(THIRD));
            assert_eq!(window.in_front(), has_room.then_some(1));
            let told = is_heard && !has_room;
            let says = "Jonas ended Poker. It stopped for everybody in Lobby.";
            assert_eq!(window.notices(), vec![says; usize::from(told)]);
        }
    }
}

/// It does not come back open with the bar it hangs from.
#[test]
fn the_menu_of_a_page_closes_as_the_page_is_not_drawn() {
    let ways: [(Happens, Happens); 3] = [
        (|it| it.has_room(false), |it| it.has_room(true)),
        (
            |it| it.go(Command::ShowView(View::Home)),
            |it| it.go(Command::ShowView(View::Party(PartyId(1)))),
        ),
        (
            |it| it.view.watched.fill_screen((21, ShareKind::Screen)),
            |it| it.view.watched.leave_screen(),
        ),
    ];
    for (at, (goes, comes)) in ways.into_iter().enumerate() {
        let mut window = beside();
        window.has_room(true);
        window.go(watch(FIRST));
        window.press(ActivityCommand::OpenPageMenu(window.number()));
        window.has_room(true);
        assert!(window.shown().page_menu, "{at}");
        goes(&mut window);
        window.finish(Vec::new());
        comes(&mut window);
        window.finish(Vec::new());
        assert!(window.wish().is_some_and(|wish| wish.seen), "{at}");
        assert!(!window.shown().page_menu, "{at}");
    }
}

/// One stream has a tile under a page, and its still is fetched: the page may have the
/// room of it. Alone it has none.
#[test]
fn a_stream_beside_a_page_has_a_still_in_the_strip() {
    let mut window = trusting();
    window.streams(1);
    window.go(watch(FIRST));
    assert_eq!(wanted_stills(&window.view, &window.sources).len(), 0);
    window.open_page(1);
    assert_eq!(wanted_stills(&window.view, &window.sources).len(), 1);
    window.go(Command::CloseStream);
    assert_eq!(
        wanted_stills(&window.view, &window.sources).len(),
        1,
        "its tile"
    );
}
