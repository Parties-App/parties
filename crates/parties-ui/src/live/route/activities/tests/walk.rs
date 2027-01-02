//! Walks at random over what a user does about pages, and what two parties, the
//! plugins in them and the way there do meanwhile, each in any order. The ids of
//! the two are the same throughout, so whatever forgets the party is found out.
//! Whatever came before: nothing runs that the user did not say yes to and ask
//! for, no page is where the user is not, a press for a page or a stream leaves the
//! other alone, and what was pressed last has the canvas. The seeds are fixed, so a walk that fails fails again; it says its
//! seed and its steps.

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
mod steps;

use self::canvas::Presses;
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

/// What the user wants, as far as they can know it themselves.
#[derive(Default)]
struct Person {
    /// The plugins and makers they said yes to, each in its party.
    agreed: BTreeSet<(Party, String, String)>,
    /// The activity whose page they asked for last, until it is there, or they
    /// closed it, said no or turned elsewhere.
    wants: Option<(Party, u64)>,
    wanted_at: u32,
    /// What they started last, until they pressed what leads elsewhere.
    started: Option<(Party, u64, String)>,
    started_at: u32,
    /// The party they watch a stream in.
    watches: Option<Party>,
    /// The press for a channel that is not answered, and where it leads.
    way: Option<(u32, Party, u64)>,
    /// The channel they left, until the party says that they are elsewhere.
    left: Option<(Party, u64)>,
    /// What the question on show asks about.
    asked: Option<(Party, u64)>,
    /// The page that is on the canvas.
    front: Option<u64>,
    presses: Presses,
}

impl Person {
    /// They asked for this page, and for nothing they asked for before.
    fn wants(&mut self, activity: (Party, u64)) {
        self.wants = Some(activity);
        self.wanted_at = self.presses.now();
        self.started = None;
    }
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
        // What they want is still to come, or is asked: a start is beside it.
        let has = self.window.page().filter(|page| page.on_canvas);
        let has = has.map(|page| (party_of(page.activity.party), page.activity.id));
        let wants = self.person.wants.filter(|wanted| has != Some(*wanted));
        let comes = wants.is_some() && self.person.way.is_some();
        let is_beside = comes || self.person.asked.is_some();
        self.window.go(command.clone());
        if matches!(command, Command::GoBack | Command::GoForward) {
            self.travelled(front);
        }
        self.leaves_alone(&command, &before);
        // A start that is under way is not pressed again.
        if self.takes_effects() {
            self.person.started = started.filter(|_| !is_beside);
            self.person.started_at = self.person.presses.now();
        }
        if let Some(id) = straight {
            let page = self.window.page().filter(|page| page.on_canvas);
            let page = page.expect("it opens at once");
            assert_eq!((page.activity.party, page.activity.id), (id_of(front), id));
        }
    }

    /// They went back or forward from the party `front`. What they see now is where
    /// they look, and the streams of the place are of the channel they are in.
    fn travelled(&mut self, front: Party) {
        let state = self.window.state();
        let is_here = state.switcher.view == View::Party(id_of(front));
        let looks = is_here && state.party_settings.is_none() && state.center == CenterView::Room;
        if !looks {
            self.person.wants = None;
        }
        if !self.canvas().streams.is_empty() {
            self.person.watches = self.voice_room().map(|(party, _)| party);
        }
    }

    /// The voice channel the parties have them in.
    fn voice_room(&self) -> Option<(Party, u64)> {
        let sessions = self.window.sources.sessions.iter().enumerate();
        let mut rooms = sessions.filter_map(|(at, one)| Some((at, one.data.own_room()?)));
        rooms.next()
    }

    /// The channel of this party they are going to, or are in and did not leave.
    fn heads_for(&mut self, party: Party) -> Option<u64> {
        let (at, room) = match self.person.way {
            Some((_, at, room)) => (at, room),
            None => (party, self.data(party).own_room()?),
        };
        let is_left = self.person.way.is_none() && self.person.left == Some((party, room));
        (at == party && !is_left).then_some(room)
    }

    fn wants_no_more(&mut self, activity: (Party, u64)) {
        self.person.wants.take_if(|wanted| *wanted == activity);
    }

    /// The page that is open leaves the middle of the room.
    fn puts_away(&mut self) {
        if let Some(page) = self.window.page().filter(|page| page.on_canvas) {
            self.wants_no_more((party_of(page.activity.party), page.activity.id));
        }
    }

    /// What the user sees happen: a question is there or gone, and a page is in the
    /// middle of the room. What they asked for is not asked for any more when they
    /// have it.
    fn sees(&mut self, state: &ShellState) {
        let asks = match &state.prompt {
            Some(Prompt::Confirm(Confirm {
                action: ConfirmAction::OpenActivity(of),
                ..
            })) => Some((party_of(of.party), of.id)),
            _ => None,
        };
        let before = std::mem::replace(&mut self.person.asked, asks);
        if asks.is_some() && asks != before {
            self.person.started = None;
        }
        let page = self.window.view.activities.pages.open();
        let page = page.map(|page| {
            let party = party_of(page.of.activity.party);
            (page.number().0, page.in_front, (party, page.of.activity.id))
        });
        let has_opened = page.is_some_and(|(number, ..)| number != self.last);
        if let Some(before) = before.filter(|_| asks.is_none() && !has_opened) {
            self.wants_no_more(before);
        }
        let in_front = page.filter(|(_, in_front, _)| *in_front);
        if let Some((number, _, activity)) = in_front.filter(|_| !has_opened) {
            let is_back = self.person.front != Some(number);
            let is_asked_for = self.person.wants == Some(activity);
            assert!(!is_back || is_asked_for, "{activity:?} comes back");
            if is_asked_for {
                self.person.presses.page_came(self.person.wanted_at);
            }
            if !self.is_on_the_way() {
                self.wants_no_more(activity);
            }
        }
        self.person.front = in_front.map(|(number, ..)| number);
    }

    /// The user reads the question and says yes to what it names.
    fn says_yes(&mut self) {
        let Some(Prompt::Confirm(confirm)) = self.window.state().prompt else {
            return;
        };
        let of = match confirm.action {
            ConfirmAction::OpenActivity(of) => of,
            ConfirmAction::EndActivity(of) => {
                return self.wants_no_more((party_of(of.party), of.id));
            }
            _ => return,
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
        self.person.wants((party, of.id));
        self.seen.questions += 1;
    }

    /// The activity of a press that has nothing to wait for: the user is in its
    /// channel, may use it, and said yes to what it is now.
    fn goes_straight(&mut self, command: &Command) -> Option<u64> {
        let Command::Activities(ActivityCommand::Open(of)) = command else {
            return None;
        };
        if self.window.view.front != Some(of.party.0) || self.person.way.is_some() {
            return None;
        }
        let party = self.in_front();
        let data = self.data(party);
        let activity = data.plugins.activities.get(of.id)?.clone();
        let code = code_of(data.plugins.running.get(&activity.plugin_id)?)?;
        let is_connected = data.connection.is_connected();
        let role = data.roles.get(data.everyone_role_id)?;
        let may = Permissions::from_bits_truncate(role.permissions);
        let may = may.contains(Permissions::USE_ACTIVITIES);
        let is_here = is_connected && self.heads_for(party) == Some(activity.channel_id);
        let maker = (*self.makers.get(&(party, code))?).to_owned();
        let yes = (party, activity.plugin_id.clone(), maker);
        let is_agreed = self.person.agreed.contains(&yes);
        (is_here && may && is_agreed).then_some(of.id)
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

    /// A page that opened now is one the user asked for.
    fn is_wanted(&mut self, party: Party, (id, room): (u64, u64), plugin: &str) {
        // What they started opens only under their eyes, and nothing under a dialog
        // but what they pressed just now.
        assert!(!self.has_dialog || self.presses, "under a dialog");
        let looks = self.window.wish().is_some_and(|wish| wish.seen);
        let is_asked_for = self.person.wants == Some((party, id));
        let place = (party, room, plugin.to_owned());
        let activity = self.data(party).plugins.activities.get(id).cloned();
        let is_mine = activity.is_some_and(|one| one.started_by == ME);
        let has_begun = is_mine && self.person.started.as_ref() == Some(&place) && looks;
        assert!(is_asked_for || has_begun, "nobody asked for {party} {id}");
        let press = if is_asked_for {
            self.person.wanted_at
        } else {
            self.person.started_at
        };
        self.person.presses.page_came(press);
        self.wants_no_more((party, id));
        self.person.started = None;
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
    }
    let least = [
        (seen.opened, 500),
        (seen.questions, 120),
        (seen.begun, 10),
        (seen.from_afar, 30),
        (seen.ended, 20),
        (seen.both, 500),
    ];
    assert!(least.iter().all(|(had, least)| had >= least), "{seen:?}");
}
