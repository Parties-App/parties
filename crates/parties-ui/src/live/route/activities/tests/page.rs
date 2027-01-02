//! What opens the page of an activity, what has the middle of the room, and what
//! closes it.

use super::party::give_page;
use super::*;
use crate::live::effect::{JoinEnd, RoomJoin};
use crate::live::testing::{in_lobby, record, stream};
use crate::live::view::{OpenPage, PageEnd, PageStage};
use crate::model::{
    ActivityPage, CenterView, Layer, PageNumber, PageStands, StreamSource, UserId, WayOut,
};
use parties_core::{ConnectionState, PluginPageEnd, ShareKind as VideoKind};

/// The connection was lost and comes back by itself.
pub fn reconnecting() -> ConnectionState {
    ConnectionState::Reconnecting {
        attempt: 1,
        retry_in: std::time::Duration::ZERO,
    }
}

pub const MAKER: &str = "Example Games";

/// Poker and Music have pages, and the user said yes to their maker. Poker runs
/// where the user is, and Music in the other channel.
pub fn trusting() -> Window {
    let mut window = asking();
    window.sources.client.settings.plugins = trusted(&window.sources);
    window
}

fn trusted(sources: &Sources) -> parties_store::settings::PluginSettings {
    let mut settings = parties_store::settings::PluginSettings::default();
    for plugin in [POKER, MUSIC] {
        settings.trust(parties_store::settings::TrustedPlugin {
            party: sources.sessions[0].data.server_key,
            plugin: plugin.to_owned(),
            publisher: MAKER.to_owned(),
        });
    }
    settings
}

/// The same before they said anything.
pub fn asking() -> Window {
    let mut window = Window::open();
    window.party(|party| {
        give_page(party, POKER, 1, MAKER);
        give_page(party, MUSIC, 2, MAKER);
        run(
            party,
            vec![
                activity(1, POKER, LOBBY, JONAS),
                activity(2, MUSIC, STUDIO, JONAS),
            ],
        );
    });
    window
}

impl Window {
    pub fn open_page(&mut self, activity: u64) {
        self.press(ActivityCommand::Open(of_party(activity)));
    }

    pub fn page(&self) -> Option<ActivityPage> {
        self.shown().page
    }

    /// The page in the middle of the room, by its activity.
    pub fn in_front(&self) -> Option<u64> {
        let page = self.page().filter(|page| page.on_canvas)?;
        Some(page.activity.id)
    }

    pub fn number(&self) -> PageNumber {
        self.page().expect("a page is open").number
    }

    pub fn page_is(&mut self, stage: PageStage) {
        let page = self.number();
        self.outcome(Outcome::ActivityPage { page, stage });
    }

    pub fn outcome(&mut self, outcome: Outcome) {
        let effects = settle(&mut self.view, &self.sources, outcome, NOW);
        self.finish(effects);
    }

    pub fn wish(&self) -> Option<super::super::super::PageWish> {
        super::super::super::wanted_page(&self.view, &self.sources)
    }

    pub fn line(&self, activity: u64) -> crate::model::ActivityLine {
        let shown = self.shown();
        let (_, line) = shown.line(of_party(activity)).expect("it has a line");
        line.clone()
    }

    pub fn joins(&mut self) -> Vec<(u32, u64)> {
        let effects = std::mem::take(&mut self.effects).into_iter();
        let joins = effects.filter_map(|effect| match effect {
            Effect::JoinVoice(RoomJoin {
                number, channel, ..
            }) => Some((number, channel)),
            _ => None,
        });
        joins.collect()
    }

    pub fn joined(&mut self, number: u32, result: Result<(), RequestError>) {
        self.outcome(Outcome::JoinVoice(JoinEnd { number, result }));
    }

    pub fn is_in(&mut self, room: u64) {
        self.party(|party| people(party, &[(MY_SESSION, ME, room), (71, JONAS, LOBBY)]));
    }

    pub fn streams(&mut self, tracks: u32) {
        let rows =
            (1..=tracks).map(|track| stream(track, 20 + u64::from(track), VideoKind::Screen));
        let rows = rows.collect();
        self.party(|party| in_lobby(party, Vec::new(), rows));
    }

    fn watches(&self) -> Vec<u64> {
        let streams = self.state().watching.streams;
        streams.iter().map(|stream| stream.owner.0).collect()
    }
}

#[test]
fn a_press_on_the_line_opens_the_page_and_another_changes_nothing() {
    let mut window = trusting();
    assert!(window.line(1).can_open && !window.line(1).is_open);
    assert_eq!(window.wish(), None);
    window.open_page(1);
    assert_eq!(window.in_front(), Some(1));
    assert!(window.line(1).is_open && !window.line(2).is_open);
    let (wish, page) = (window.wish(), window.page());
    let wanted = wish.clone().expect("it is wanted");
    assert_eq!((wanted.activity, wanted.seen), (1, true));
    assert_eq!(wanted.all_the_same, None);

    window.open_page(1);
    assert_eq!((window.wish(), window.page()), (wish, page));
    assert!(window.asked.is_empty() && window.joins().is_empty());
}

/// The same way in from the menu, whose row says so.
#[test]
fn what_cannot_be_opened_offers_nothing_and_opens_nothing() {
    let changes: [fn(&mut PartyData); 4] = [
        |party| forbid(party, Permissions::USE_ACTIVITIES),
        // The face of the version before is here.
        |party| give_page(party, POKER, 1, "x"),
        |party| party.connection = reconnecting(),
        |party| run(party, Vec::new()),
    ];
    for (at, change) in changes.into_iter().enumerate() {
        let mut window = trusting();
        window.press(ActivityCommand::OpenMenu);
        assert!(window.row(POKER).can_open);
        window.party(change);
        if at == 1 {
            let other = window.sources.sessions[0].data.plugins.clone();
            window.party(|party| {
                give_page(party, POKER, 1, MAKER);
                party.plugins.faces = other.faces;
            });
        }
        let menu = window.shown().menu;
        let rows = menu.into_iter().flat_map(|menu| menu.rows);
        assert!(
            rows.filter(|row| row.plugin == POKER)
                .all(|row| !row.can_open),
            "{at}"
        );
        window.open_page(1);
        assert_eq!(window.page(), None, "{at}");
    }
}

#[test]
fn what_the_user_started_opens_as_soon_as_it_runs() {
    let mut window = trusting();
    window.party(|party| run(party, Vec::new()));
    window.start(POKER);
    assert_eq!(window.page(), None);
    window.party(|party| run(party, vec![activity(7, POKER, LOBBY, ME)]));
    assert_eq!(window.in_front(), Some(7));
    window.answers_start(Ok(()));
    assert_eq!(window.in_front(), Some(7));
    // Closed by hand, it does not come back.
    window.press(ActivityCommand::Close(window.number()));
    window.finish(Vec::new());
    assert_eq!(window.page(), None);
}

/// The press that came last counts: what began meanwhile does not take it back.
#[test]
fn a_start_opens_nothing_for_who_is_on_the_way_to_another_page() {
    let mut window = trusting();
    window.party(|party| run(party, vec![activity(2, MUSIC, STUDIO, JONAS)]));
    window.start(POKER);
    window.open_page(2);
    let (number, _) = window.joins()[0];
    window.party(|party| {
        let music = activity(2, MUSIC, STUDIO, JONAS);
        run(party, vec![music, activity(7, POKER, LOBBY, ME)]);
    });
    assert_eq!(window.page(), None);
    window.joined(number, Ok(()));
    window.is_in(STUDIO);
    assert_eq!(window.in_front(), Some(2));
}

#[test]
fn what_others_started_or_what_was_there_opens_nothing() {
    let mut window = trusting();
    window.party(|party| run(party, vec![activity(7, POKER, LOBBY, JONAS)]));
    window.party(|party| run(party, vec![activity(8, POKER, LOBBY, ME)]));
    assert_eq!(window.page(), None, "another device of the user started it");
}

#[test]
fn a_start_opens_nothing_where_the_user_went_elsewhere() {
    let ways: [fn(&mut Window); 4] = [
        |window| window.go(Command::ShowChat),
        |window| window.go(Command::ShowView(View::Home)),
        |window| window.is_in(STUDIO),
        |window| {
            window.streams(1);
            window.go(Command::WatchStream(UserId(21), StreamSource::Screen));
        },
    ];
    for (at, way) in ways.into_iter().enumerate() {
        let mut window = trusting();
        window.party(|party| run(party, Vec::new()));
        window.start(POKER);
        way(&mut window);
        window.party(|party| run(party, vec![activity(7, POKER, LOBBY, ME)]));
        window.go(Command::ShowRoom);
        assert_eq!(window.page(), None, "{at}");
    }
}

#[test]
fn streams_make_room_for_a_page_and_come_back_when_it_closes() {
    let mut window = trusting();
    window.streams(2);
    window.go(Command::WatchStream(UserId(21), StreamSource::Screen));
    window.open_page(1);
    assert_eq!((window.in_front(), window.watches()), (Some(1), vec![]));
    window.press(ActivityCommand::Close(window.number()));
    assert_eq!((window.page(), window.watches()), (None, vec![21]));
    assert_eq!(window.wish(), None);

    // One that ended meanwhile does not.
    window.open_page(1);
    window.streams(0);
    window.press(ActivityCommand::Close(window.number()));
    assert_eq!(window.watches(), [0; 0]);
}

/// They are of the party they were watched in: not behind another one, and not
/// when that is in front again.
#[test]
fn what_a_page_took_the_place_of_goes_with_its_party() {
    let mut window = trusting();
    let other = session(9, 2, party_data("Old Guild"));
    window.sources.sessions.push(other);
    for is_back in [false, true] {
        window.streams(1);
        window.go(Command::ShowRoom);
        window.go(Command::WatchStream(UserId(21), StreamSource::Screen));
        window.open_page(1);
        window.go(Command::ShowView(View::Party(PartyId(2))));
        if is_back {
            window.go(Command::ShowView(View::Party(PartyId(1))));
        }
        window.press(ActivityCommand::Close(window.number()));
        assert!(window.view.watched.is_empty(), "{is_back}");
        window.go(Command::ShowView(View::Party(PartyId(1))));
    }
}

/// Nor do they come back for a turn when it goes with its channel.
#[test]
fn what_a_page_took_the_place_of_goes_with_its_channel() {
    let mut window = trusting();
    window.streams(1);
    window.go(Command::WatchStream(UserId(21), StreamSource::Screen));
    window.open_page(1);
    window.is_in(STUDIO);
    assert!(window.page().is_none() && window.view.watched.is_empty());
}

#[test]
fn a_stream_puts_the_page_into_its_line_where_it_runs_on() {
    let mut window = trusting();
    window.streams(2);
    window.open_page(1);
    let number = window.number();
    window.go(Command::WatchStream(UserId(22), StreamSource::Screen));
    assert_eq!((window.in_front(), window.watches()), (None, vec![22]));
    let wish = window.wish().expect("it runs on");
    assert_eq!((wish.page, wish.seen), (number, false));
    assert!(window.line(1).is_open, "the line leads back");

    // The same page comes back, and the stream after it.
    window.open_page(1);
    assert_eq!((window.in_front(), window.number()), (Some(1), number));
    assert!(window.wish().is_some_and(|wish| wish.seen));
    window.press(ActivityCommand::Close(number));
    assert_eq!(window.watches(), [22]);
}

#[test]
fn escape_leads_to_the_tiles_and_the_page_runs_on() {
    let mut window = trusting();
    window.open_page(1);
    let layers = window.state().layers();
    assert_eq!(layers, [Layer::Stream]);
    let WayOut::Command(command) = window.state().way_out(layers[0]) else {
        panic!("a command");
    };
    window.go(command);
    assert_eq!(window.in_front(), None);
    assert!(window.wish().is_some());
    assert_eq!(window.state().layers(), []);
}

#[test]
fn another_page_closes_the_first_for_this_user() {
    let mut window = trusting();
    window.party(|party| {
        run(
            party,
            vec![
                activity(1, POKER, LOBBY, JONAS),
                activity(3, MUSIC, LOBBY, JONAS),
            ],
        );
    });
    window.streams(1);
    window.go(Command::WatchStream(UserId(21), StreamSource::Screen));
    window.open_page(1);
    let first = window.number();
    window.open_page(3);
    assert_eq!(window.in_front(), Some(3));
    assert!(window.number() != first && !window.line(1).is_open);
    // What is said of the first is not taken for the second.
    window.outcome(Outcome::ActivityPage {
        page: first,
        stage: PageStage::Over(PageEnd::Page(PluginPageEnd::NoAnswer)),
    });
    window.press(ActivityCommand::Close(first));
    assert_eq!(window.in_front(), Some(3));
    assert_eq!(
        window.page().map(|page| page.stands),
        Some(PageStands::Opening)
    );
    window.press(ActivityCommand::Close(window.number()));
    assert_eq!(window.watches(), [21], "what the first took the place of");
}

/// By hand, moved, or removed: and the way back does not open it again.
#[test]
fn the_page_goes_with_its_channel() {
    let ways: [fn(&mut Window); 3] = [
        |window| {
            window.go(Command::LeaveRoom);
            window.party(|party| people(party, &[(71, JONAS, LOBBY)]));
        },
        |window| window.is_in(STUDIO),
        |window| window.sources.sessions.clear(),
    ];
    for (at, way) in ways.into_iter().enumerate() {
        let mut window = trusting();
        window.open_page(1);
        way(&mut window);
        window.finish(Vec::new());
        assert_eq!(window.wish(), None, "{at}");
        assert!(window.view.activities.pages.open().is_none(), "{at}");
        if at < 2 {
            window.is_in(LOBBY);
            assert_eq!(window.page(), None, "{at}");
        }
    }
}

/// A page in front that nobody sees runs on and is not drawn.
#[test]
fn a_page_is_seen_only_where_the_window_shows_it() {
    let hides: [fn(&mut Window); 4] = [
        |window| window.view.shown = false,
        |window| window.go(Command::ShowChat),
        |window| window.go(Command::ShowView(View::Home)),
        |window| {
            window.view.front = Some(2);
            window.view.view = View::Party(PartyId(2));
        },
    ];
    for (at, hide) in hides.into_iter().enumerate() {
        let mut window = trusting();
        window
            .sources
            .sessions
            .push(session(9, 2, party_data("Old Guild")));
        window.open_page(1);
        assert!(window.wish().is_some_and(|wish| wish.seen), "{at}");
        hide(&mut window);
        window.finish(Vec::new());
        assert!(window.wish().is_some_and(|wish| !wish.seen), "{at}");
    }
}

/// The voice moves from party to party, and for a moment both say the user is in a
/// channel: one with the same number, and what runs there has the same number too.
#[test]
fn a_page_is_not_seen_in_another_party_where_all_numbers_are_the_same() {
    let mut window = trusting();
    let same = window.sources.sessions[0].data.clone();
    window.sources.sessions.push(session(9, 2, same));
    window.sources.client.parties.push(record(2, "Old Guild"));
    window.open_page(1);
    assert!(window.wish().is_some_and(|wish| wish.seen));
    window.view.front = Some(2);
    window.view.view = View::Party(PartyId(2));
    window.finish(Vec::new());
    assert!(window.wish().is_some_and(|wish| !wish.seen));
    assert!(
        !window
            .shown()
            .rooms
            .iter()
            .any(|room| room.lines.iter().any(|it| it.is_open))
    );
    window.go(Command::ShowRoom);
    assert!(!window.state().layers().contains(&Layer::Stream));
}

/// The press was for a list of channels that is not on show any more.
#[test]
fn a_press_opens_nothing_of_a_party_that_is_not_in_front() {
    let mut window = trusting();
    let other = session(9, 2, party_data("Old Guild"));
    window.sources.sessions.push(other);
    window.view.front = Some(2);
    window.view.view = View::Party(PartyId(2));
    window.open_page(1);
    assert!(window.page().is_none() && window.wish().is_none());
}

#[test]
fn the_menu_of_a_page_goes_with_it() {
    let mut window = trusting();
    window.open_page(1);
    window.press(ActivityCommand::OpenPageMenu(window.number()));
    assert!(window.shown().page_menu);
    window.go(Command::CloseStream);
    assert!(!window.shown().page_menu);
    assert_eq!(window.view.center, CenterView::Room);
}

#[test]
fn a_page_that_was_never_opened_is_over_for_nobody() {
    let mut window = trusting();
    window.outcome(Outcome::ActivityPage {
        page: PageNumber(4),
        stage: PageStage::Open,
    });
    assert!(
        window
            .view
            .activities
            .pages
            .open()
            .map(OpenPage::number)
            .is_none()
    );
}
