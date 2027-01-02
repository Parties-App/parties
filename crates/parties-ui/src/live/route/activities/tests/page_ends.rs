//! What the frame says of a page that is over, and what it offers.

use parties_core::{
    CodeFault, CodeStage, ConnectionState, PageCodeName, PartError, PluginPageEnd, RunPageError,
    TransferError, UnexpectedEnd,
};
use parties_plugin_api::PackageError;

use super::page::{reconnecting, trusting};
use super::party::give_page;
use super::*;
use crate::live::view::{PageEnd, PageStage};
use crate::model::{PageNotice, PageOffer, PageStands};

impl Window {
    fn says(&self) -> PageNotice {
        match self.page().map(|page| page.stands) {
            Some(PageStands::Over(notice)) => notice,
            other => panic!("it is not over: {other:?}"),
        }
    }
}

fn over(end: PluginPageEnd) -> Window {
    let mut window = trusting();
    window.open_page(1);
    window.page_is(PageStage::Over(PageEnd::Page(end)));
    window
}

fn code(sources: &Sources) -> PageCodeName {
    let plugins = &sources.sessions[0].data.plugins;
    PageCodeName::of(plugins.running.get(POKER).expect("it runs")).expect("it has a page")
}

fn unexpected(during: CodeStage) -> PluginPageEnd {
    PluginPageEnd::PartiesEnded(UnexpectedEnd::new(during, code(&trusting().sources)))
}

#[test]
fn every_end_has_its_words_and_offers_what_can_be_done() {
    let failed = "Poker could not be opened";
    let ends = [
        (
            PluginPageEnd::Part(PartError::NotOffered),
            failed,
            "Night Shift did not send the page. Check your connection, then try again.",
            PageOffer::TryAgain,
        ),
        (
            PluginPageEnd::Busy,
            failed,
            "There is no room for it now. Try again in a moment.",
            PageOffer::TryAgain,
        ),
        (
            PluginPageEnd::TooMany,
            failed,
            "There is no room for it now. Try again in a moment.",
            PageOffer::TryAgain,
        ),
        (
            PluginPageEnd::Code(CodeFault::NoRoom),
            failed,
            "There is no room for it now. Try again in a moment.",
            PageOffer::TryAgain,
        ),
        (
            PluginPageEnd::Code(CodeFault::TooSlow),
            failed,
            "It does not work on this computer. Tell the owner of the party.",
            PageOffer::Nothing,
        ),
        (
            PluginPageEnd::NotOnThisComputer,
            failed,
            "It does not work on this computer. Tell the owner of the party.",
            PageOffer::Nothing,
        ),
        (
            PluginPageEnd::NoAnswer,
            "Poker stopped answering",
            "Its page was closed for you. For the others it goes on.",
            PageOffer::OpenAgain,
        ),
        (
            PluginPageEnd::ServerFault,
            "Poker was closed",
            "Its page has a fault. If this comes again, tell the owner of the party.",
            PageOffer::OpenAgain,
        ),
        (
            PluginPageEnd::Updated,
            "Poker was updated",
            "Night Shift has a newer version of it.",
            PageOffer::OpenIt,
        ),
        (
            PluginPageEnd::ActivityEnded,
            "Poker is over",
            "",
            PageOffer::Close,
        ),
        (
            PluginPageEnd::NotAllowed,
            "You cannot open this here any more",
            "",
            PageOffer::Close,
        ),
        (
            unexpected(CodeStage::Open),
            "Open Poker again?",
            "Parties ended unexpectedly while Poker was open. It may have been a power cut, or \
             something else.",
            PageOffer::OpenAnyway,
        ),
        (
            unexpected(CodeStage::GettingReady),
            "Open Poker again?",
            "Parties ended unexpectedly while Poker was getting ready. It may have been a power \
             cut, or something else.",
            PageOffer::OpenAnyway,
        ),
    ];
    for (end, title, text, offers) in ends {
        let window = over(end.clone());
        let notice = PageNotice {
            title: title.to_owned(),
            text: text.to_owned(),
            offers,
        };
        assert_eq!(window.says(), notice, "{end:?}");
        assert_eq!(window.wish(), None, "nothing of it runs: {end:?}");
    }
}

/// What is the same the next time is not blamed on the connection, and is not
/// offered to be tried. What may come is.
#[test]
fn a_part_that_did_not_come_says_whether_it_can() {
    let here = msg::activities_page_failed_here();
    let sent = msg::activities_page_failed_sent("Night Shift");
    let ends = [
        (
            PartError::Unreadable(PackageError::TooLarge { most: 1 }),
            here,
        ),
        (PartError::OfAnother, here),
        (PartError::Broken, here),
        (PartError::TooLong { size: 2, max: 1 }, here),
        (PartError::TooMany, msg::activities_page_failed_room()),
        (PartError::Wrong, &sent),
        (PartError::TooSlow, &sent),
        (PartError::NotSent(TransferError::Truncated), &sent),
    ];
    for (error, text) in ends {
        let mut window = over(PluginPageEnd::Part(error.clone()));
        let says = window.says();
        assert_eq!(says.text, text, "{error:?}");
        let (page, tries) = (window.number(), !error.is_final());
        assert_eq!(says.offers == PageOffer::TryAgain, tries, "{error:?}");
        assert_eq!(says.offers == PageOffer::Nothing, !tries, "{error:?}");
        window.press(ActivityCommand::OpenAgain {
            page,
            anyway: false,
        });
        assert_eq!(window.wish().is_some(), tries, "{error:?}");
    }
}

#[test]
fn a_page_that_is_opened_again_is_another_and_one_press_does_it_once() {
    let mut window = over(PluginPageEnd::NoAnswer);
    let page = window.number();
    let again = ActivityCommand::OpenAgain {
        page,
        anyway: false,
    };
    window.press(again.clone());
    let wish = window.wish().expect("it runs again");
    assert!(wish.page != page && wish.all_the_same.is_none());
    window.press(again);
    assert_eq!(
        window.wish(),
        Some(wish),
        "a second press is for a page that is gone"
    );

    // None of them opens what runs, or what offers nothing.
    for end in [
        PluginPageEnd::NotOnThisComputer,
        PluginPageEnd::ActivityEnded,
    ] {
        let mut window = over(end);
        let page = window.number();
        for anyway in [false, true] {
            window.press(ActivityCommand::OpenAgain { page, anyway });
            assert_eq!(window.wish(), None);
        }
    }
}

/// What made the page end may be over, and the line is how it was opened before.
#[test]
fn the_line_of_a_page_that_is_over_opens_it_anew() {
    let mut window = over(PluginPageEnd::NotAllowed);
    let first = window.number();
    let line = window.line(1);
    assert!(line.can_open && !line.is_open, "it is not lit any more");
    window.open_page(1);
    assert_ne!(window.number(), first);
    assert_eq!(
        window.page().map(|page| page.stands),
        Some(PageStands::Opening)
    );
    assert!(window.wish().is_some(), "it is to run");
}

/// The line of what cannot be opened is no button, also where its page is still
/// there and says why.
#[test]
fn the_line_of_a_page_that_is_over_is_pressed_only_where_it_opens() {
    let mut window = trusting();
    window.open_page(1);
    window.party(|party| forbid(party, Permissions::USE_ACTIVITIES));
    window.page_is(PageStage::Over(PageEnd::Page(PluginPageEnd::NotAllowed)));
    window.go(Command::ShowChat);
    let line = window.line(1);
    assert!(!line.can_open && !line.is_open);
}

/// "Open anyway" is about the code Parties ended with, and is the only way past
/// that question.
#[test]
fn open_anyway_is_for_that_code() {
    let mut window = over(unexpected(CodeStage::Open));
    let (page, code) = (window.number(), code(&window.sources));
    window.press(ActivityCommand::OpenAgain {
        page,
        anyway: false,
    });
    assert_eq!(window.wish(), None);
    window.party(|party| give_page(party, POKER, 9, super::page::MAKER));
    window.press(ActivityCommand::OpenAgain { page, anyway: true });
    let wish = window.wish().expect("it runs");
    assert_eq!(wish.all_the_same, Some(code));
    assert!(wish.code != code, "the newer one is asked about for itself");

    // What is opened otherwise says nothing of that.
    window.press(ActivityCommand::Close(wish.page));
    window.open_page(1);
    assert!(
        window
            .wish()
            .is_some_and(|wish| wish.all_the_same.is_none())
    );
}

#[test]
fn nothing_is_offered_that_cannot_be_had() {
    let mut window = over(PluginPageEnd::NoAnswer);
    window.party(|party| {
        party.connection = reconnecting();
        party.voice.channel_id = Some(LOBBY);
    });
    assert_eq!(window.says().offers, PageOffer::Nothing);
    window.party(|party| party.connection = ConnectionState::Connected);
    assert_eq!(window.says().offers, PageOffer::OpenAgain);
}

#[test]
fn a_lost_connection_dims_the_page_and_keeps_it() {
    let mut window = trusting();
    window.open_page(1);
    window.page_is(PageStage::Open);
    let stands = |window: &Window| window.page().map(|page| page.stands);
    assert_eq!(stands(&window), Some(PageStands::Open));
    window.party(|party| {
        party.connection = reconnecting();
        party.voice.channel_id = Some(LOBBY);
        people(party, &[]);
    });
    assert_eq!(stands(&window), Some(PageStands::Lost));
    assert!(window.wish().is_some());
    window.party(|party| {
        party.connection = ConnectionState::Connected;
        people(party, &[(MY_SESSION, ME, LOBBY)]);
    });
    assert_eq!(stands(&window), Some(PageStands::Open));
}

/// The session is back before the plugin has drawn anew, and a page may break off
/// while the party is there.
#[test]
fn a_page_is_dimmed_until_it_is_live_again() {
    let mut window = trusting();
    window.open_page(1);
    window.page_is(PageStage::Open);
    window.page_is(PageStage::Away);
    let stands = |window: &Window| window.page().map(|page| page.stands);
    assert_eq!(stands(&window), Some(PageStands::Lost));
    assert!(window.wish().is_some(), "it is still run");
    window.page_is(PageStage::Open);
    assert_eq!(stands(&window), Some(PageStands::Open));
}

/// It goes on for the others, and whoever may end it still can.
#[test]
fn who_may_end_it_can_after_their_page_is_over() {
    for end in [PluginPageEnd::NoAnswer, PluginPageEnd::Updated] {
        let mut window = trusting();
        window.party(|party| allow(party, Permissions::MANAGE_CHANNELS));
        window.open_page(1);
        window.page_is(PageStage::Over(PageEnd::Page(end)));
        assert!(window.page().is_some_and(|page| page.can_end));
        window.party(|party| run(party, Vec::new()));
        assert!(
            !window.page().is_some_and(|page| page.can_end),
            "it is gone"
        );
    }
}

/// What is over in its line closes with the turn that hears of it, whatever it was.
#[test]
fn a_page_that_is_over_in_its_line_is_gone() {
    let ways: [fn(&mut Window); 2] = [
        |window| window.page_is(PageStage::Over(PageEnd::Page(PluginPageEnd::NoAnswer))),
        |window| window.party(|party| give_page(party, POKER, 1, "Somebody Else")),
    ];
    for (at, way) in ways.into_iter().enumerate() {
        let mut window = trusting();
        window.open_page(1);
        window.go(Command::CloseStream);
        assert!(window.line(1).is_open, "{at}");
        way(&mut window);
        assert_eq!(window.page(), None, "{at}");
    }
}

fn ended(window: &mut Window, by: u64) {
    let session = window.sources.sessions[0].key;
    window.outcome(Outcome::ActivityEnded {
        session,
        activity: activity(1, POKER, LOBBY, JONAS).into(),
        by,
    });
}

/// The frame says it, and no notice as well. Whichever hears of it first.
#[test]
fn whoever_ended_it_is_named_in_the_frame_and_not_twice() {
    for heard_first in [false, true] {
        let mut window = trusting();
        window.open_page(1);
        window.page_is(PageStage::Open);
        window.party(|party| run(party, Vec::new()));
        if heard_first {
            window.page_is(PageStage::Over(PageEnd::Page(PluginPageEnd::ActivityEnded)));
        }
        ended(&mut window, JONAS);
        if !heard_first {
            window.page_is(PageStage::Over(PageEnd::Page(PluginPageEnd::ActivityEnded)));
        }
        let says = window.says();
        assert_eq!(says.title, "Jonas ended Poker");
        assert_eq!(says.text, "It stopped for everybody in Lobby.");
        assert_eq!(says.offers, PageOffer::Close);
        assert_eq!(window.notices(), [""; 0]);
        assert!(!window.page().is_some_and(|page| page.can_end));
    }
}

#[test]
fn a_page_that_is_put_away_is_told_of_by_a_notice() {
    let mut window = trusting();
    window.open_page(1);
    window.go(Command::CloseStream);
    ended(&mut window, JONAS);
    assert_eq!(window.page(), None);
    let said = ["Jonas ended Poker. It stopped for everybody in Lobby."];
    assert_eq!(window.notices(), said);
}

#[test]
fn what_the_user_ended_closes_without_a_word() {
    let mut window = trusting();
    window.open_page(1);
    ended(&mut window, ME);
    assert_eq!((window.page(), window.notices()), (None, Vec::new()));
}

#[test]
fn the_question_before_the_end_says_how_to_leave_alone() {
    let mut window = trusting();
    window.party(|party| allow(party, Permissions::MANAGE_CHANNELS));
    let body = |window: &mut Window| {
        window.press(ActivityCommand::End(of_party(1)));
        match window.state().prompt {
            Some(Prompt::Confirm(confirm)) => confirm.body,
            other => panic!("it asks: {other:?}"),
        }
    };
    let without = body(&mut window);
    assert_eq!(without, "It stops for all 2 people in Lobby.");
    window.go(Command::CancelPrompt);
    window.open_page(1);
    let with = body(&mut window);
    assert_eq!(with, format!("{without} {}", msg::activities_end_alone()));
}

#[test]
fn a_page_that_never_began_says_why() {
    let mut window = trusting();
    window.open_page(1);
    window.page_is(PageStage::Over(PageEnd::NotRun(RunPageError::TooMany)));
    assert_eq!(window.says().offers, PageOffer::TryAgain);
}

/// Everything a page can say of itself, and the two that come of the party.
fn stages() -> Vec<PageStage> {
    let ends = [
        PluginPageEnd::Part(PartError::NotOffered),
        PluginPageEnd::Busy,
        PluginPageEnd::TooMany,
        PluginPageEnd::Code(CodeFault::TooSlow),
        PluginPageEnd::NotOnThisComputer,
        PluginPageEnd::NoAnswer,
        PluginPageEnd::ServerFault,
        PluginPageEnd::Updated,
        PluginPageEnd::ActivityEnded,
        PluginPageEnd::PluginEnded,
        PluginPageEnd::NotFound,
        PluginPageEnd::NotAllowed,
        unexpected(CodeStage::Open),
    ];
    let over = ends.map(PageEnd::Page).map(PageStage::Over);
    let runs = [
        PageStage::Opening,
        PageStage::GettingReady {
            done: 50,
            waits: false,
        },
        PageStage::GettingReady {
            done: 0,
            waits: true,
        },
        PageStage::StartingAgain,
        PageStage::Open,
        PageStage::Away,
        PageStage::Over(PageEnd::NotRun(RunPageError::TooMany)),
    ];
    runs.into_iter().chain(over).collect()
}

/// The word of who ended it comes before the activity goes, or after it.
fn told_of_the_end(stage: &PageStage, by: u64, goes_first: bool) -> Window {
    let mut window = trusting();
    window.open_page(1);
    window.page_is(stage.clone());
    let goes = |window: &mut Window| window.party(|party| run(party, Vec::new()));
    if goes_first {
        goes(&mut window);
    }
    ended(&mut window, by);
    if !goes_first {
        goes(&mut window);
    }
    window
}

/// Whatever the frame said before: of the others it says nothing that is not so.
#[test]
fn an_end_for_everybody_reaches_the_page_whatever_its_stage() {
    for stage in stages() {
        for goes_first in [false, true] {
            let what = format!("{stage:?}, {goes_first}");
            let window = told_of_the_end(&stage, ME, goes_first);
            assert_eq!(window.page(), None, "{what}");
            assert_eq!(window.notices(), [""; 0], "{what}");

            let window = told_of_the_end(&stage, JONAS, goes_first);
            let says = PageNotice {
                title: "Jonas ended Poker".to_owned(),
                text: "It stopped for everybody in Lobby.".to_owned(),
                offers: PageOffer::Close,
            };
            assert_eq!(window.says(), says, "{what}");
            assert_eq!(window.notices(), [""; 0], "{what}");
            assert!(!window.page().is_some_and(|page| page.can_end), "{what}");
        }
    }
}

/// Nobody is named where the party says no more than that it is gone. A page that
/// runs hears it from the engine.
#[test]
fn a_page_that_is_over_says_so_when_its_activity_goes_too() {
    for stage in stages() {
        let mut window = trusting();
        window.open_page(1);
        window.page_is(stage.clone());
        window.party(|party| run(party, Vec::new()));
        if !matches!(stage, PageStage::Over(_)) {
            window.page_is(PageStage::Over(PageEnd::Page(PluginPageEnd::ActivityEnded)));
        }
        let says = PageNotice {
            title: "Poker is over".to_owned(),
            text: String::new(),
            offers: PageOffer::Close,
        };
        assert_eq!(window.says(), says, "{stage:?}");
    }
    // While the party cannot be heard, nobody knows, and nothing can be opened.
    let mut window = over(PluginPageEnd::NoAnswer);
    let said = window.says();
    window.party(|party| {
        party.voice.channel_id = Some(LOBBY);
        party.connection = reconnecting();
        run(party, Vec::new());
    });
    let offers = PageOffer::Nothing;
    assert_eq!(window.says(), PageNotice { offers, ..said });
}
