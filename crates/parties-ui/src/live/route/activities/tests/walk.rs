//! Walks at random over what a user does about pages, and what two parties, the
//! plugins in them and the way there do meanwhile, each in any order. The ids of
//! the two are the same throughout, so whatever forgets the party is found out.
//! Whatever came before: nothing runs that the user did not say yes to and ask
//! for, no page is where the user is not, and a page and streams never have the
//! middle both. The seeds are fixed, so a walk that fails fails again; it says its
//! seed and its steps.

use std::collections::{BTreeMap, BTreeSet};

use super::page::MAKER;
use super::*;
use crate::components::plugin_page::dice::Dice;
use crate::live::testing::{key, record, stream, streams};
use crate::live::view::PageStage;
use crate::model::{Layer, PageOffer, PageStands};
use parties_core::{PageCodeName, ShareKind as VideoKind};
use parties_store::settings::TrustedPlugin;

mod steps;

use self::steps::{Becomes, Late, Step};

const WALKS: u64 = 400;
const STEPS: usize = 60;
/// Who shares a screen in the channel "Lobby" of both parties.
const SHARER: u64 = 21;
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

/// What the user wants, as far as they can know it themselves.
#[derive(Default)]
struct Person {
    /// The plugins and makers they said yes to, each in its party.
    agreed: BTreeSet<(Party, String, String)>,
    /// The activity whose page they asked for last, until they turned elsewhere.
    wants: Option<(Party, u64)>,
    /// Where they started something, until something else opened.
    started: Vec<(Party, u64, String)>,
    /// The party they watch a stream in.
    watches: Option<Party>,
}

/// How often what the walks are about came up.
#[derive(Debug, Default)]
struct Seen {
    opened: u32,
    questions: u32,
    begun: u32,
    /// Of the pages, those the user was on the way to.
    from_afar: u32,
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
    /// The last step was a word of a party.
    comes: bool,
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
            session.data.streams = streams(vec![stream(1, SHARER, VideoKind::Screen)]);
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
            comes: false,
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
        let (front, asks) = (self.in_front(), self.window.asked.len());
        let straight = self.goes_straight(&command);
        match &command {
            // A line that is no button is not pressed, whatever comes of it.
            Command::Activities(ActivityCommand::Open(of)) => {
                let shown = self.window.shown();
                if shown.line(*of).is_some_and(|(_, line)| line.can_open) {
                    self.person.wants = Some((front, of.id));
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
                    self.person.wants = Some((party, page.activity.id));
                }
            }
            Command::Activities(ActivityCommand::Start { plugin, room, .. }) => {
                let place = (front, room.0, plugin.clone());
                self.person.started.push(place);
            }
            Command::AcceptPrompt => self.says_yes(),
            Command::JoinRoom(_)
            | Command::LeaveRoom
            | Command::ShowChat
            | Command::ShowView(View::Home) => self.person.wants = None,
            Command::ShowView(View::Party(party)) if *party != id_of(front) => {
                self.person.wants = None;
            }
            Command::WatchStream(..) => {
                // The one they watch already is nothing else than before.
                if !self.window.view.watched.has_canvas() {
                    self.person.started.clear();
                }
                self.person.watches = Some(front);
            }
            _ => {}
        }
        self.window.go(command);
        self.takes_effects();
        if self.window.asked.len() > asks {
            self.is_to_start(front);
        }
        if let Some(id) = straight {
            let page = self.window.page().filter(|page| page.on_canvas);
            let page = page.expect("it opens at once");
            assert_eq!((page.activity.party, page.activity.id), (id_of(front), id));
        }
    }

    /// The user reads the question and says yes to what it names.
    fn says_yes(&mut self) {
        let Some(Prompt::Confirm(confirm)) = self.window.state().prompt else {
            return;
        };
        let ConfirmAction::OpenActivity(of) = confirm.action else {
            return;
        };
        let party = party_of(of.party);
        let (_, after) = confirm.body.split_once(" was made by ").expect("its maker");
        let (maker, _) = after.split_once(" and comes from ").expect("its party");
        let found = self.data(party).plugins.activities.get(of.id);
        let plugin = found.expect("it is still there").plugin_id.clone();
        let yes = (party, plugin, maker.to_owned());
        // What they said of the same plugin of another maker is over.
        let agreed = &mut self.person.agreed;
        agreed.retain(|(at, plugin, _)| (*at, plugin) != (yes.0, &yes.1));
        agreed.insert(yes);
        self.person.wants = Some((party, of.id));
        self.seen.questions += 1;
    }

    /// The activity of a press that has nothing to wait for: the user is in its
    /// channel, may use it, and said yes to what it is now.
    fn goes_straight(&mut self, command: &Command) -> Option<u64> {
        let Command::Activities(ActivityCommand::Open(of)) = command else {
            return None;
        };
        if self.window.view.front != Some(of.party.0)
            || self.window.view.room_presses.ahead().is_some()
        {
            return None;
        }
        let party = self.in_front();
        let data = self.data(party);
        let activity = data.plugins.activities.get(of.id)?.clone();
        let code = code_of(data.plugins.running.get(&activity.plugin_id)?)?;
        let is_here =
            data.connection.is_connected() && data.own_room() == Some(activity.channel_id);
        let role = data.roles.get(data.everyone_role_id)?;
        let may = Permissions::from_bits_truncate(role.permissions);
        let maker = (*self.makers.get(&(party, code))?).to_owned();
        let yes = (party, activity.plugin_id.clone(), maker);
        let is_agreed = self.person.agreed.contains(&yes);
        (is_here && may.contains(Permissions::USE_ACTIVITIES) && is_agreed).then_some(of.id)
    }

    fn holds(&mut self) {
        let state = self.window.state();
        let has_streams = state.watching.on_canvas().next().is_some();
        if let View::Party(party) = state.switcher.view
            && has_streams
        {
            let of = self.person.watches.map(id_of);
            assert_eq!(of, Some(party), "streams of another party");
        }
        let Some(page) = self.window.view.activities.pages.open().cloned() else {
            assert_eq!(state.activities.page, None);
            assert_eq!(self.window.wish(), None);
            return;
        };
        let of = &page.of;
        let sessions = &self.window.sources.sessions;
        let party = sessions.iter().position(|one| one.key == of.session);
        let party = party.expect("a page without its session");
        assert_eq!(of.activity.party, id_of(party));
        if page.number().0 != self.last {
            self.seen.from_afar += u32::from(self.comes);
            self.last = page.number().0;
            self.is_wanted(party, (of.activity.id, of.room), &of.plugin.plugin);
        }

        let data = &self.window.sources.sessions[party].data;
        let room = data.own_room().or(data.voice.channel_id);
        assert_eq!(room, Some(of.room), "a page where the user is not");
        assert!(page.in_front || !page.is_over(), "nothing to come back to");
        let canvas = self.window.view.watched.has_canvas();
        assert!(!(page.in_front && canvas), "both have the middle");

        let view = state.switcher.view;
        let is_here = view == View::Party(id_of(party));
        let shown = state.activities.page.as_ref().expect("it is shown");
        let room = state.me.room_here().map(|room| room.id);
        let fills = room.is_some_and(|room| shown.fills(view, room));
        assert!(!fills || is_here && !has_streams, "a page in another party");
        let layer = state.layers().contains(&Layer::Stream);
        assert!(!layer || fills || has_streams, "a layer nobody sees");
        for line in state.activities.rooms.iter().flat_map(|room| &room.lines) {
            let is_it = line.activity == of.activity && !page.is_over();
            assert_eq!(line.is_open, is_it, "{line:?}");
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

    /// A page that opened now is one the user asked for.
    fn is_wanted(&mut self, party: Party, (id, room): (u64, u64), plugin: &str) {
        // What they started opens only under their eyes.
        let looks = self.window.wish().is_some_and(|wish| wish.seen);
        let is_asked_for = self.person.wants == Some((party, id));
        let place = (party, room, plugin.to_owned());
        let activity = self.data(party).plugins.activities.get(id).cloned();
        let is_mine = activity.is_some_and(|one| one.started_by == ME);
        let has_begun = is_mine && self.person.started.contains(&place) && looks;
        assert!(is_asked_for || has_begun, "nobody asked for {party} {id}");
        self.person.started.clear();
        self.seen.opened += 1;
        self.seen.begun += u32::from(!is_asked_for);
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
    }
    let least = [
        (seen.opened, 500),
        (seen.questions, 120),
        (seen.begun, 10),
        (seen.from_afar, 30),
    ];
    assert!(least.iter().all(|(had, least)| had >= least), "{seen:?}");
}
