//! What a press takes back of what was pressed before it: every press against
//! everything that can be on its way to a page.

use super::page::{asking, trust};
use super::page_way::{ATTIC, with_attic};
use super::party::give_page;
use super::*;
use crate::live::view::{PageEnd, PageStage};
use crate::model::{StreamSource, UserId};
use parties_core::PluginPageEnd;

/// What is on its way, beside the page of 1 that is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ahead {
    /// The user goes to the channel of the page of 2.
    WayToAnother,
    /// They had pressed another channel, and go back to the page of 1.
    WayToTheSame,
    /// It is asked whether the page of 3 is to be opened.
    AsksOfAnother,
    /// The page of 1 is over, and its plugin is of another maker by now.
    AsksOfTheSame,
    /// The user started Poker.
    Start,
}

const AHEAD: [Ahead; 5] = [
    Ahead::WayToAnother,
    Ahead::WayToTheSame,
    Ahead::AsksOfAnother,
    Ahead::AsksOfTheSame,
    Ahead::Start,
];

/// The stream that has a window of its own.
const ELSEWHERE: (UserId, StreamSource) = (UserId(22), StreamSource::Screen);

/// 1 and 2 are of Music, which ends without a question, and 3 is of Poker unless
/// that is to be started.
fn with(ahead: Ahead) -> Window {
    let mut window = asking();
    trust(&mut window, &[MUSIC]);
    if ahead != Ahead::AsksOfAnother {
        trust(&mut window, &[POKER]);
    }
    with_attic(&mut window);
    window.streams(2);
    // It is in a window of its own, until they bring it back or leave the channel.
    window.go(Command::WatchStream(ELSEWHERE.0, ELSEWHERE.1));
    window.go(Command::PopOutStream(ELSEWHERE));
    window.party(|party| {
        allow(party, Permissions::MANAGE_CHANNELS);
        let third = if ahead == Ahead::Start { MUSIC } else { POKER };
        run(
            party,
            vec![
                activity(1, MUSIC, LOBBY, JONAS),
                activity(2, MUSIC, STUDIO, JONAS),
                activity(3, third, LOBBY, JONAS),
            ],
        );
    });
    window.open_page(1);
    match ahead {
        Ahead::WayToAnother => window.open_page(2),
        Ahead::WayToTheSame => {
            window.go(Command::JoinRoom(RoomId(ATTIC)));
            window.open_page(1);
        }
        Ahead::AsksOfAnother => window.open_page(3),
        Ahead::AsksOfTheSame => {
            window.party(|party| give_page(party, MUSIC, 2, "Somebody Else"));
            try_again(&mut window);
        }
        Ahead::Start => window.start(POKER),
    }
    assert_eq!(window.in_front(), Some(1), "{ahead:?}");
    window
}

fn try_again(window: &mut Window) {
    let page = window.number();
    window.press(ActivityCommand::OpenAgain {
        page,
        anyway: false,
    });
}

/// Whether what is on its way arrives. The page that is there goes by itself
/// first, which is no press and takes nothing back.
fn arrives(mut window: Window, ahead: Ahead) -> bool {
    if matches!(ahead, Ahead::AsksOfAnother | Ahead::AsksOfTheSame) {
        return window.view.asks_about_a_page();
    }
    if window.page().is_some() {
        window.page_is(PageStage::Over(PageEnd::Page(PluginPageEnd::Closed)));
    }
    assert_eq!(window.page(), None);
    window.go(Command::ShowRoom);
    for (number, _) in window.joins() {
        window.joined(number, Ok(()));
    }
    let comes = match ahead {
        Ahead::WayToAnother => {
            window.is_in(STUDIO);
            2
        }
        Ahead::WayToTheSame => {
            window.is_in(LOBBY);
            1
        }
        _ => {
            window.party(|party| {
                let all = party.plugins.activities.values();
                let mut all: Vec<_> = all
                    .map(|one| parties_proto::v2::Activity::clone(one))
                    .collect();
                all.push(activity(7, POKER, LOBBY, ME));
                run(party, all);
            });
            7
        }
    };
    match window.in_front() {
        Some(page) => assert_eq!(page, comes, "{ahead:?}"),
        None => return false,
    }
    true
}

type Press = (&'static str, fn(&mut Window, Ahead), [bool; 5]);

const GOES: bool = false;
const STAYS: bool = true;

/// What each press leaves of [`AHEAD`], in its order.
const PRESSES: [Press; 13] = [
    (
        "the line of another page",
        |window, ahead| {
            let other = match ahead {
                Ahead::AsksOfAnother => 1,
                Ahead::WayToTheSame => 2,
                _ => 3,
            };
            window.open_page(other);
        },
        [GOES, GOES, STAYS, STAYS, GOES],
    ),
    (
        "try again",
        |window, ahead| {
            if ahead != Ahead::AsksOfTheSame {
                window.page_is(PageStage::Over(PageEnd::Page(PluginPageEnd::NoAnswer)));
            }
            try_again(window);
        },
        [GOES, GOES, STAYS, STAYS, GOES],
    ),
    (
        "open, in the question",
        |window, _| window.go(Command::AcceptPrompt),
        [STAYS, STAYS, GOES, GOES, STAYS],
    ),
    (
        "cancel, in the question",
        |window, _| window.go(Command::CancelPrompt),
        [STAYS, STAYS, GOES, GOES, STAYS],
    ),
    (
        "the channel they are in",
        |window, _| window.go(Command::JoinRoom(RoomId(LOBBY))),
        [GOES, GOES, STAYS, STAYS, STAYS],
    ),
    (
        "another channel",
        |window, ahead| {
            let other = if ahead == Ahead::WayToAnother {
                ATTIC
            } else {
                STUDIO
            };
            window.go(Command::JoinRoom(RoomId(other)));
        },
        [GOES, GOES, GOES, GOES, GOES],
    ),
    (
        "leave",
        |window, _| window.go(Command::LeaveRoom),
        [GOES, GOES, GOES, GOES, GOES],
    ),
    (
        "a stream",
        |window, _| window.go(Command::WatchStream(UserId(21), StreamSource::Screen)),
        [STAYS, STAYS, STAYS, STAYS, GOES],
    ),
    (
        "a stream that is brought back",
        |window, ahead| {
            window.go(Command::ReturnStream(ELSEWHERE));
            // Who goes to another channel has left the streams of this one.
            let is_on_the_way = matches!(ahead, Ahead::WayToAnother | Ahead::WayToTheSame);
            let is_back = window.view.watched.has_canvas();
            assert_eq!(is_back, !is_on_the_way, "{ahead:?}");
        },
        [STAYS, STAYS, STAYS, STAYS, GOES],
    ),
    (
        "a start",
        |window, _| {
            window.press(ActivityCommand::Start {
                party: PartyId(1),
                room: RoomId(STUDIO),
                plugin: POKER.to_owned(),
            });
        },
        [STAYS, STAYS, STAYS, STAYS, GOES],
    ),
    (
        "close",
        |window, _| window.press(ActivityCommand::Close(window.number())),
        [STAYS, GOES, STAYS, GOES, STAYS],
    ),
    (
        "into its line",
        |window, _| window.go(Command::CloseStream),
        [STAYS, GOES, STAYS, GOES, STAYS],
    ),
    (
        "end for everybody",
        |window, _| {
            window.press(ActivityCommand::End(of_party(1)));
            let ends = |ask: &PluginAsk| matches!(ask.call, PluginCall::EndActivity(_));
            assert!(window.asked.iter().any(ends), "without a question");
        },
        [STAYS, GOES, STAYS, GOES, STAYS],
    ),
];

/// The table of `live::view::presses`, by what the user sees of it.
#[test]
fn a_press_takes_back_what_it_says_and_nothing_else() {
    for ahead in AHEAD {
        assert!(arrives(with(ahead), ahead), "without a press: {ahead:?}");
    }
    for (press, does, leaves) in PRESSES {
        for (ahead, stays) in AHEAD.into_iter().zip(leaves) {
            let mut window = with(ahead);
            does(&mut window, ahead);
            assert_eq!(arrives(window, ahead), stays, "{press}: {ahead:?}");
        }
    }
}

/// What was pressed before it is still to come, or is asked: the start is beside it.
#[test]
fn a_start_beside_a_way_or_a_question_opens_its_line_only() {
    let begins = |window: &mut Window| {
        window.party(|party| {
            let others = [activity_of(1, LOBBY), activity_of(2, STUDIO)];
            run(
                party,
                [&others[..], &[activity(7, POKER, LOBBY, ME)]].concat(),
            );
        });
        assert_eq!(window.page(), None);
        assert!(window.line(7).can_open);
    };
    let beside = |activity: u64| {
        let mut window = asking();
        trust(&mut window, &[POKER]);
        window.party(|party| {
            let others = [activity_of(1, LOBBY), activity_of(2, STUDIO)];
            run(party, others.into());
        });
        window.open_page(activity);
        window.start(POKER);
        window
    };
    let mut window = beside(2);
    let (number, _) = window.joins()[0];
    begins(&mut window);
    window.joined(number, Ok(()));
    window.is_in(STUDIO);
    assert!(window.view.asks_about_a_page(), "the way led there");

    let mut window = beside(1);
    window.go(Command::CancelPrompt);
    begins(&mut window);
}

fn activity_of(id: u64, room: u64) -> parties_proto::v2::Activity {
    activity(id, MUSIC, room, JONAS)
}

/// The question came last: what was started before it does not open under it, and
/// not after it either.
#[test]
fn a_start_opens_nothing_under_a_question() {
    let answers = [Command::CancelPrompt, Command::AcceptPrompt];
    for (at, answer) in answers.into_iter().enumerate() {
        let mut window = asking();
        trust(&mut window, &[POKER]);
        window.party(|party| run(party, vec![activity(1, MUSIC, LOBBY, JONAS)]));
        window.start(POKER);
        window.open_page(1);
        assert!(window.view.asks_about_a_page());
        window.party(|party| {
            let music = activity(1, MUSIC, LOBBY, JONAS);
            run(party, vec![music, activity(7, POKER, LOBBY, ME)]);
        });
        assert_eq!(window.page(), None, "{at}");
        assert!(window.view.asks_about_a_page() && window.line(7).can_open);
        window.go(answer);
        assert_eq!(window.in_front(), [None, Some(1)][at]);
    }
}

/// Also where it is another question.
#[test]
fn a_start_opens_nothing_under_another_question() {
    let questions: [fn(&mut Window); 2] = [
        |window| {
            window.press(ActivityCommand::End(of_party(1)));
            assert!(window.view.prompt.is_some(), "others are there");
        },
        |window| {
            let asks = Confirm::restart_in_a_call("2.1.0");
            window.view.prompt = Some(Prompt::Confirm(asks));
        },
    ];
    for (at, opens) in questions.into_iter().enumerate() {
        let mut window = asking();
        trust(&mut window, &[POKER, MUSIC]);
        window.party(|party| {
            allow(party, Permissions::MANAGE_CHANNELS);
            run(party, vec![activity(1, POKER, LOBBY, JONAS)]);
        });
        window.start(MUSIC);
        opens(&mut window);
        window.party(|party| {
            let poker = activity(1, POKER, LOBBY, JONAS);
            run(party, vec![poker, activity(7, MUSIC, LOBBY, ME)]);
        });
        assert_eq!(window.page(), None, "{at}");
        window.go(Command::CancelPrompt);
        assert_eq!(window.page(), None, "{at}");
        assert!(window.line(7).can_open, "{at}");
    }
}
