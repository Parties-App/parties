//! Walks at random over what a user does about pages, and what two parties, the
//! plugins in them and the way there do meanwhile, each in any order. The ids of
//! the two are the same throughout, so whatever forgets the party is found out.
//! Whatever came before: nothing runs that the user did not say yes to and ask
//! for, no page is where the user is not, a press for a page or a stream leaves the
//! other alone, what was pressed last has the canvas, and who asked last has the whole
//! screen. The seeds are fixed, so a walk that fails fails again; it says its seed and
//! its steps.

use std::collections::{BTreeMap, BTreeSet};

use super::page::MAKER;
use super::*;
use crate::components::plugin_page::dice::Dice;
use crate::live::testing::{key, record, stream, streams};
use crate::live::view::PageStage;
use crate::model::{CenterView, Layer, PageOffer, PageStands};
use parties_core::{PageCodeName, ShareKind as VideoKind};
use parties_store::settings::TrustedPlugin;

mod canvas;
mod person;
mod screen;
mod steps;

use self::person::Person;
use self::steps::{Becomes, Late, Step};

const WALKS: u64 = 600;
const STEPS: usize = 60;
/// Who share a screen in the channel "Lobby" of both parties.
const SHARERS: [u64; 2] = [21, 22];
const PLUGINS: [&str; 2] = [POKER, MUSIC];

/// One of the two parties, by its place among the sessions. The id of its record
/// is one more.
type Party = usize;

const fn id_of(party: Party) -> PartyId {
    PartyId(party as u64 + 1)
}

fn party_of(id: PartyId) -> Party {
    usize::try_from(id.0 - 1).unwrap()
}

/// How often what the walks are about came up.
#[derive(Debug, Default)]
struct Seen {
    opened: u32,
    questions: u32,
    begun: u32,
    /// Of the pages, those the user was on the way to.
    from_afar: u32,
    /// Ends the user asked for.
    ended: u32,
    /// Steps after which a page and a stream were on the canvas.
    both: u32,
    /// Steps after which a page had the whole screen.
    on_screen: u32,
    /// Ways Back and Forward again, or the other way round, to where they were.
    round_trips: u32,
}

struct Walk {
    window: Window,
    dice: Dice,
    person: Person,
    late: Vec<Late>,
    /// Who made what has this code in a party.
    makers: BTreeMap<(Party, u8), &'static str>,
    codes: u8,
    ids: [u64; 2],
    sessions: u32,
    /// A dialog is on show since the last step.
    has_dialog: bool,
    /// The last step was a word of a party.
    comes: bool,
    /// It was a press of the user.
    presses: bool,
    /// The activities the user ended for everybody, as the party says.
    ended: BTreeSet<(SessionKey, u64)>,
    /// The page there was last.
    last: u64,
    seen: Seen,
}

impl Walk {
    fn new(seed: u64) -> Self {
        let mut sources = with_activities();
        let mut other = sources.sessions[0].clone();
        other.party = Some(2);
        other.key = SessionKey(90);
        other.data.server_key = key(2);
        sources.sessions.push(other);
        sources.client.parties.push(record(2, "Old Guild"));
        for (at, session) in sources.sessions.iter_mut().enumerate() {
            let rows = (at == 0).then_some((MY_SESSION, ME, LOBBY));
            let rows: Vec<_> = rows.into_iter().chain([(71, JONAS, LOBBY)]).collect();
            people(&mut session.data, &rows);
            session.data.voice.channel_id = (at == 0).then_some(LOBBY);
            let rows = SHARERS.into_iter().zip(1..);
            let rows = rows.map(|(owner, track)| stream(track, owner, VideoKind::Screen));
            session.data.streams = streams(rows.collect());
        }
        sources.microphone = Some(sources.sessions[0].key);
        let mut walk = Self {
            window: Window::on(sources),
            dice: Dice(seed),
            person: Person::default(),
            late: Vec::new(),
            makers: BTreeMap::new(),
            codes: 0,
            ids: [0; 2],
            sessions: 90,
            has_dialog: false,
            comes: false,
            presses: false,
            ended: BTreeSet::new(),
            last: 0,
            seen: Seen::default(),
        };
        for party in [0, 1] {
            for plugin in PLUGINS {
                walk.becomes(party, plugin, Becomes::Newer);
            }
            walk.happens(Step::Begins(party, POKER, LOBBY));
            walk.happens(Step::Begins(party, MUSIC, STUDIO));
        }
        if walk.dice.hits(60) {
            walk.agreed_before();
        }
        walk
    }

    /// The user said yes to everything there is before the walk.
    fn agreed_before(&mut self) {
        for (party, plugin) in [0, 1]
            .into_iter()
            .flat_map(|party| PLUGINS.map(|it| (party, it)))
        {
            let plugins = &mut self.window.sources.client.settings.plugins;
            plugins.trust(TrustedPlugin {
                party: key(u8::try_from(party + 1).unwrap()),
                plugin: plugin.to_owned(),
                publisher: MAKER.to_owned(),
            });
            let yes = (party, plugin.to_owned(), MAKER.to_owned());
            self.person.agreed.insert(yes);
        }
    }

    /// What the user does, and what they want from then on.
    fn does(&mut self, command: Command) {
        self.person.presses.next();
        let before = self.canvas();
        let front = self.in_front();
        let straight = self.goes_straight(&command);
        let mut started = None;
        match &command {
            // A line that is no button or of another party is not pressed, whatever
            // comes of it. What is open is there to be gone back to until it is over.
            Command::Activities(ActivityCommand::Open(of)) => {
                let shown = self.window.shown();
                let is_open = shown.page.as_ref().is_some_and(|page| {
                    page.activity == *of && !matches!(page.stands, PageStands::Over(_))
                });
                let can_open = is_open || shown.line(*of).is_some_and(|(_, line)| line.can_open);
                if can_open && of.party == id_of(front) {
                    self.person.wants((front, of.id));
                }
            }
            // Nor is a button the frame does not have.
            Command::Activities(ActivityCommand::OpenAgain { page, anyway }) => {
                let shown = self.window.page().filter(|it| it.number == *page);
                if let Some(page) = shown
                    && let PageStands::Over(notice) = page.stands
                    && notice.offers.opens()
                    && *anyway == (notice.offers == PageOffer::OpenAnyway)
                {
                    let party = party_of(page.activity.party);
                    self.person.wants((party, page.activity.id));
                }
            }
            Command::Activities(ActivityCommand::Start { plugin, room, .. }) => {
                let place = (front, room.0, plugin.clone());
                started = Some(place);
            }
            Command::Activities(ActivityCommand::Close(page)) => {
                let shown = self.window.page().filter(|it| it.number == *page);
                if let Some(page) = shown {
                    self.wants_no_more((party_of(page.activity.party), page.activity.id));
                }
            }
            // A page in the middle goes into its line, or is closed if it is over.
            Command::CloseStream => self.puts_away(),
            Command::ShowRoom => {
                if self.window.state().center == CenterView::Room {
                    self.puts_away();
                }
            }
            Command::AcceptPrompt => self.says_yes(),
            Command::CancelPrompt => {
                if let Some(of) = self.person.asked {
                    self.wants_no_more(of);
                }
            }
            Command::JoinRoom(room) => {
                self.person.wants = None;
                if self.heads_for(front) != Some(room.0) {
                    self.person.started = None;
                }
            }
            Command::LeaveRoom => {
                self.person.wants = None;
                self.person.started = None;
                self.person.left = self.voice_room();
                self.person.fills = None;
            }
            Command::ShowChat | Command::ShowView(View::Home) => self.person.wants = None,
            Command::ShowView(View::Party(party)) if *party != id_of(front) => {
                self.person.wants = None;
            }
            Command::WatchStream(..) | Command::AddStream(_) => {
                self.person.watches = Some(front);
            }
            _ => {}
        }
        let looked_at = self.place();
        let fills = self.page_fills(&command);
        // What they want is still to come, or is asked: a start is beside it.
        let has = self.window.page().filter(|page| page.on_canvas);
        let has = has.map(|page| (party_of(page.activity.party), page.activity.id));
        let wants = self.person.wants.filter(|wanted| has != Some(*wanted));
        let comes = wants.is_some() && self.person.way.is_some();
        let is_beside = comes || self.person.asked.is_some();
        self.window.go(command.clone());
        if matches!(command, Command::GoBack | Command::GoForward) {
            self.travelled(front, looked_at);
        }
        self.leaves_alone(&command, &before);
        self.asked_for_the_screen(&command, fills);
        // A start that is under way is not pressed again.
        if self.takes_effects() {
            self.person.started = started.filter(|_| !is_beside);
            self.person.started_at = self.person.presses.now();
        }
        if let Some(id) = straight {
            let page = self.window.page().filter(|page| page.on_canvas);
            let page = page.expect("it opens at once");
            assert_eq!((page.activity.party, page.activity.id), (id_of(front), id));
            self.person.presses.page_came(self.person.presses.now());
        }
    }

    fn holds(&mut self) {
        let state = self.window.state();
        self.sees(&state);
        self.has_dialog = state.dialog().is_some();
        let has_streams = state.watching.on_canvas().next().is_some();
        if let View::Party(party) = state.switcher.view
            && has_streams
        {
            let of = self.person.watches.map(id_of);
            assert_eq!(of, Some(party), "streams of another party");
        }
        self.is_on_the_screen();
        let canvas = self.canvas();
        let has_both = canvas.page.is_some() && !canvas.streams.is_empty();
        self.seen.both += u32::from(has_both);
        let Some(page) = self.window.view.activities.pages.open().cloned() else {
            assert_eq!(state.activities.page, None);
            assert_eq!(self.window.wish(), None);
            return;
        };
        let of = &page.of;
        assert!(
            !self.ended.contains(&(of.session, of.activity.id)),
            "the user ended it"
        );
        let sessions = &self.window.sources.sessions;
        let party = sessions.iter().position(|one| one.key == of.session);
        let party = party.expect("a page without its session");
        assert_eq!(of.activity.party, id_of(party));
        if page.number().0 != self.last {
            self.seen.from_afar += u32::from(self.comes);
            self.last = page.number().0;
            self.is_wanted(party, (of.activity.id, of.room), &of.plugin.plugin);
        }
        self.is_drawn();

        let data = &self.window.sources.sessions[party].data;
        let room = data.own_room().or(data.voice.channel_id);
        assert_eq!(room, Some(of.room), "a page where the user is not");
        let is_there = page.in_front && self.has_page_room();
        assert!(is_there || !page.is_over(), "nothing to come back to");

        let view = state.switcher.view;
        let is_here = view == View::Party(id_of(party));
        let shown = state.activities.page.as_ref().expect("it is shown");
        let room = state.me.room_here().map(|room| room.id);
        let fills = room.is_some_and(|room| shown.fills(view, room));
        assert!(!fills || is_here, "a page in another party");
        let layer = state.layers().contains(&Layer::Stream);
        assert!(!layer || fills || has_streams, "a layer nobody sees");
        for line in state.activities.rooms.iter().flat_map(|room| &room.lines) {
            let is_it = line.activity == of.activity && !page.is_over();
            assert_eq!(line.is_open, is_it, "{line:?}");
        }
        // What is over says nothing of an activity that is gone but that it is.
        let is_there = data.plugins.activities.contains(of.activity.id);
        if let PageStands::Over(notice) = &shown.stands
            && data.connection.is_connected()
            && !is_there
        {
            assert_eq!(notice.offers, PageOffer::Close, "{notice:?}");
            assert!(!notice.text.contains("goes on"), "{notice:?}");
        }
        // Only then somebody hears a press.
        let is_live = page.stage == PageStage::Open && data.connection.is_connected();
        assert_eq!(shown.stands == PageStands::Open, is_live);

        let Some(wish) = self.window.wish() else {
            return assert!(page.is_over(), "it is not run");
        };
        assert!(!wish.seen || is_here, "drawn where nobody sees it");
        assert!(!page.is_over(), "what is over runs");
        let mut makers = self.makers.iter();
        let maker =
            makers.find(|((of, code), _)| *of == party && name_of(*code) == Some(wish.code));
        let (_, maker) = maker.expect("a code");
        let yes = (party, wish.plugin, (*maker).to_owned());
        assert!(
            self.person.agreed.contains(&yes),
            "nobody said yes: {yes:?}"
        );
    }
}

/// The first byte of the hash of its code, which are all the same here.
fn code_of(plugin: &v2::Plugin) -> Option<u8> {
    plugin.code.as_ref().map(|part| part.sha512[0])
}

fn name_of(code: u8) -> Option<PageCodeName> {
    PageCodeName::of(&v2::Plugin {
        code: Some(v2::PluginPart {
            sha512: vec![code; 64].into(),
            ..v2::PluginPart::default()
        }),
        ..v2::Plugin::default()
    })
}

#[test]
fn whatever_happens_no_page_is_where_it_was_not_asked_for() {
    let mut seen = Seen::default();
    for seed in 0..WALKS {
        let mut walk = Walk::new(seed);
        let mut steps = Vec::new();
        for _ in 0..STEPS {
            let step = walk.next();
            steps.push(step.clone());
            let goes = std::panic::AssertUnwindSafe(|| {
                walk.happens(step);
                walk.window.notes_the_place();
                walk.holds();
            });
            if let Err(why) = std::panic::catch_unwind(goes) {
                let steps: Vec<_> = steps.iter().map(|step| format!("{step:?}")).collect();
                eprintln!("walk {seed}:\n{}", steps.join("\n"));
                std::panic::resume_unwind(why);
            }
        }
        seen.opened += walk.seen.opened;
        seen.questions += walk.seen.questions;
        seen.begun += walk.seen.begun;
        seen.from_afar += walk.seen.from_afar;
        seen.ended += walk.seen.ended;
        seen.both += walk.seen.both;
        seen.on_screen += walk.seen.on_screen;
        seen.round_trips += walk.seen.round_trips;
    }
    let least = [
        (seen.opened, 500),
        (seen.questions, 120),
        (seen.begun, 10),
        (seen.from_afar, 30),
        (seen.ended, 20),
        (seen.both, 500),
        (seen.on_screen, 300),
        (seen.round_trips, 50),
    ];
    assert!(least.iter().all(|(had, least)| had >= least), "{seen:?}");
}
