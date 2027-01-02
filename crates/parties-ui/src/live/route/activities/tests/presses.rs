//! What a press takes back of what was pressed before it: every press against
//! everything that can be on its way to a page.

use super::page::{asking, trust, trusting};
use super::page_way::{ATTIC, with_attic};
use super::party::give_page;
use super::*;
use crate::live::effect::VoiceRefusal;
use crate::live::updates::UpdatesView;
use crate::live::view::{CameraPick, MusicPick, PageEnd, PageStage, SharePick};
use crate::model::{
    KeyDialog, Picture, PictureCrop, ShareKind, StreamSource, TrustDialog, TrustKind, UserId,
};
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

/// The stream they gave the whole screen came last: the page does not take it back.
#[test]
fn the_whole_screen_for_a_stream_takes_a_start_back() {
    let seen = (UserId(21), StreamSource::Screen);
    for fills in [false, true] {
        let mut window = asking();
        trust(&mut window, &[POKER]);
        window.party(|party| run(party, Vec::new()));
        window.streams(1);
        window.go(Command::WatchStream(seen.0, seen.1));
        window.start(POKER);
        if fills {
            window.go(Command::SetFullscreen(Some(seen.into())));
        }
        window.party(|party| run(party, vec![activity(7, POKER, LOBBY, ME)]));
        let opened = (!fills).then_some(7);
        assert_eq!(window.in_front(), opened);
        let on_screen = window.state().watching.full_screen;
        assert_eq!(on_screen, fills.then_some(seen));
        assert!(window.line(7).can_open);
    }
}

/// The party still names the channel they left, or the one before the way: what they
/// press counts by where they are going.
#[test]
fn who_leaves_or_goes_elsewhere_is_taken_back_by_a_press() {
    let goes: [fn(&mut Window); 2] = [
        |window| window.go(Command::LeaveRoom),
        |window| window.go(Command::JoinRoom(RoomId(ATTIC))),
    ];
    let comes_back: [fn(&mut Window); 2] = [
        |window| window.open_page(1),
        |window| window.go(Command::JoinRoom(RoomId(LOBBY))),
    ];
    for (at, goes) in goes.into_iter().enumerate() {
        for (by, comes_back) in comes_back.into_iter().enumerate() {
            let mut window = with(Ahead::WayToAnother);
            goes(&mut window);
            window.joins();
            comes_back(&mut window);
            let [(number, LOBBY)] = window.joins()[..] else {
                panic!("{at} {by}: they join again");
            };
            window.party(|party| people(party, &[(71, JONAS, LOBBY)]));
            window.joined(number, Ok(()));
            window.is_in(LOBBY);
            let opened = (by == 0).then_some(1);
            assert_eq!(window.in_front(), opened, "{at} {by}");
        }
    }
}

/// On the way to another channel that one is theirs, and the one they come from is another:
/// a press on the first leaves a start alone, and one on the second takes it back.
#[test]
fn on_the_way_the_channel_they_go_to_is_theirs() {
    for (again, opens) in [(STUDIO, true), (LOBBY, false)] {
        let mut window = asking();
        trust(&mut window, &[POKER]);
        window.party(|party| run(party, Vec::new()));
        window.go(Command::JoinRoom(RoomId(STUDIO)));
        window.press(ActivityCommand::Start {
            party: PartyId(1),
            room: RoomId(again),
            plugin: POKER.to_owned(),
        });
        window.go(Command::JoinRoom(RoomId(again)));
        for (number, _) in window.joins() {
            window.joined(number, Ok(()));
        }
        window.is_in(again);
        window.party(|party| run(party, vec![activity(7, POKER, again, ME)]));
        assert_eq!(window.in_front(), opens.then_some(7), "{again}");
        assert!(window.line(7).can_open);
    }
}

/// Once the party took them out, or said no to that, the channel they left is one like
/// any other.
#[test]
fn a_channel_that_was_left_is_forgotten_with_the_answer() {
    let mut window = with(Ahead::Start);
    window.go(Command::LeaveRoom);
    window.outcome(Outcome::VoiceRefused(VoiceRefusal::Leave(denied())));
    window.go(Command::ShowRoom);
    window.open_page(1);
    assert!(window.joins().is_empty(), "they are there still");
    assert_eq!(window.in_front(), Some(1));

    window.go(Command::LeaveRoom);
    window.party(|party| people(party, &[(71, JONAS, LOBBY)]));
    // Somebody moves them back.
    window.is_in(LOBBY);
    window.go(Command::ShowRoom);
    window.open_page(1);
    assert!(window.joins().is_empty(), "they are there again");
    assert_eq!(window.in_front(), Some(1));
}

/// An unmute the party refuses says nothing of where they are going, and one that leaves
/// comes back by a press for a page. A leave that was never asked for is none.
#[test]
fn who_leaves_goes_on_leaving_until_that_is_answered() {
    let refused = |window: &mut Window| {
        let failed = "words".to_owned();
        let error = denied();
        window.outcome(Outcome::VoiceRefused(VoiceRefusal::Flag { failed, error }));
    };
    let dropped = |window: &mut Window| {
        let effects = std::mem::take(&mut window.effects);
        assert!(matches!(effects[..], [Effect::LeaveVoice { .. }]));
        window.view.not_asked(&effects);
    };
    let happens: [(Happens, bool); 2] = [(refused, true), (dropped, false)];
    for (happens, leaves) in happens {
        let mut window = trusting();
        window.effects.clear();
        window.go(Command::LeaveRoom);
        happens(&mut window);
        window.open_page(1);
        let joins: Vec<u64> = window.joins().into_iter().map(|(_, room)| room).collect();
        assert_eq!(joins, vec![LOBBY; usize::from(leaves)]);
        assert_eq!(window.in_front(), (!leaves).then_some(1));
    }
}

/// The party has them in the channel still: what they watch there since they pressed
/// another one stays, whichever press they come back by.
#[test]
fn who_comes_back_before_they_were_gone_keeps_the_streams() {
    let comes_back: [fn(&mut Window); 2] = [
        |window| window.open_page(1),
        |window| window.go(Command::JoinRoom(RoomId(LOBBY))),
    ];
    for (by, comes_back) in comes_back.into_iter().enumerate() {
        let mut window = trusting();
        window.streams(2);
        window.go(Command::JoinRoom(RoomId(STUDIO)));
        window.joins();
        window.go(Command::WatchStream(UserId(21), StreamSource::Screen));
        comes_back(&mut window);
        assert_eq!(window.watches(), [21], "{by}");
        assert_eq!(window.joins().len(), 1, "{by}");
        // Away from there it does not go with them.
        window.go(Command::JoinRoom(RoomId(STUDIO)));
        assert_eq!(window.watches(), [0; 0], "{by}");
    }
}

type Opens = (&'static str, fn(&mut Window));

/// Each dialog there is.
const DIALOGS: [Opens; 9] = [
    ("join", |it| it.go(Command::JoinWithCode)),
    ("trust", |it| {
        it.view.trust = Some(TrustDialog {
            party_name: "Old Guild".to_owned(),
            address: "party.example:7800".to_owned(),
            kind: TrustKind::FirstContact {
                fingerprint: String::new(),
                matches_link: false,
                remember: false,
            },
        });
    }),
    ("key", |it| {
        it.view.key_dialog = Some(KeyDialog::PasskeyIntro);
    }),
    ("crop", |it| {
        let picture = Picture::from_bytes(vec![1, 2, 3]);
        it.view.crop = Some(PictureCrop::new(picture, (400, 300)));
    }),
    ("share", |it| {
        let settings = parties_store::settings::VideoSettings::default();
        it.view.share = Some(SharePick::new(ShareKind::Screen, &settings));
    }),
    ("camera", |it| it.view.camera = Some(CameraPick::default())),
    ("music", |it| it.view.music = Some(MusicPick::default())),
    ("features", |it| {
        it.view.updates = Some(UpdatesView::new(parties_update::Channel::Stable));
        it.go(Command::OpenFeatures);
    }),
    ("question", |it| {
        let asks = Confirm::restart_in_a_call("2.1.0");
        it.view.prompt = Some(Prompt::Confirm(asks));
    }),
];

/// Neither what was started nor what they are on the way to opens under one.
#[test]
fn nothing_opens_under_any_dialog() {
    for (which, opens) in DIALOGS {
        for ahead in [Ahead::Start, Ahead::WayToAnother] {
            let mut window = with(ahead);
            window.press(ActivityCommand::Close(window.number()));
            let joins = window.joins();
            opens(&mut window);
            assert!(window.view.has_dialog(), "{which}");
            assert!(window.state().dialog().is_some(), "{which}: it is drawn");
            for (number, _) in joins {
                window.joined(number, Ok(()));
                window.is_in(STUDIO);
            }
            if ahead == Ahead::Start {
                window.party(|party| run(party, vec![activity(7, POKER, LOBBY, ME)]));
            }
            assert_eq!(window.page(), None, "{which}: {ahead:?}");
        }
    }
}
