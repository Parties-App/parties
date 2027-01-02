//! The user of a walk: what they want as far as they can know it themselves, what they
//! see of it, and whether a page is there by a press of theirs.

use super::canvas::Presses;
use super::screen::Fills;
use super::*;

/// What the user wants, as far as they can know it themselves.
#[derive(Default)]
pub(super) struct Person {
    /// The plugins and makers they said yes to, each in its party.
    pub(super) agreed: BTreeSet<(Party, String, String)>,
    /// The activity whose page they asked for last, until it is there, or they
    /// closed it, said no or turned elsewhere.
    pub(super) wants: Option<(Party, u64)>,
    pub(super) wanted_at: u32,
    /// What they started last, until they pressed what leads elsewhere.
    pub(super) started: Option<(Party, u64, String)>,
    pub(super) started_at: u32,
    /// The party they watch a stream in.
    pub(super) watches: Option<Party>,
    /// The press for a channel that is not answered, and where it leads.
    pub(super) way: Option<(u32, Party, u64)>,
    /// The channel they left, until the party says that they are elsewhere.
    pub(super) left: Option<(Party, u64)>,
    /// What the question on show asks about.
    pub(super) asked: Option<(Party, u64)>,
    /// The page that is on the canvas.
    pub(super) front: Option<u64>,
    pub(super) presses: Presses,
    /// What they gave the whole screen and did not take it from.
    pub(super) fills: Option<Fills>,
}

/// Where in the window they look.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Looks {
    view: View,
    has_settings: bool,
    /// The middle of a party. What it would be behind another view nobody sees.
    center: Option<CenterView>,
}

impl Looks {
    /// They look at the voice channel of a party.
    pub(super) fn is_room(self) -> bool {
        !self.has_settings && self.center == Some(CenterView::Room)
    }
}

impl Person {
    /// They asked for this page, and for nothing they asked for before.
    pub(super) fn wants(&mut self, activity: (Party, u64)) {
        self.wants = Some(activity);
        self.wanted_at = self.presses.now();
        self.started = None;
    }
}

impl Walk {
    pub(super) fn place(&self) -> Looks {
        let state = self.window.state();
        Looks {
            view: state.switcher.view,
            has_settings: state.party_settings.is_some(),
            center: matches!(state.switcher.view, View::Party(_)).then_some(state.center),
        }
    }

    /// They went back or forward from the party `front` and what they looked at there.
    /// What they see now is where they look, and the streams of the place are of the
    /// channel they are in. A press that leads nowhere changes nothing they want.
    pub(super) fn travelled(&mut self, front: Party, before: Looks) {
        let now = self.place();
        let room = Looks {
            view: View::Party(id_of(front)),
            has_settings: false,
            center: Some(CenterView::Room),
        };
        if now != room && now != before {
            self.person.wants = None;
        }
        if !self.canvas().streams.is_empty() {
            self.person.watches = self.voice_room().map(|(party, _)| party);
        }
    }

    /// The voice channel they are in. For a while two parties have them in one: the
    /// party before them goes first then, for that is where they look.
    pub(super) fn voice_room(&self) -> Option<(Party, u64)> {
        let sessions = self.window.sources.sessions.iter().enumerate();
        let rooms = sessions.filter_map(|(at, one)| Some((at, one.data.own_room()?)));
        let rooms: Vec<_> = rooms.collect();
        let front = self.window.view.front.map(|id| party_of(PartyId(id)));
        let in_front = rooms.iter().find(|(at, _)| Some(*at) == front);
        in_front.or(rooms.first()).copied()
    }

    /// The channel of this party they are going to, or are in and did not leave.
    pub(super) fn heads_for(&mut self, party: Party) -> Option<u64> {
        let (at, room) = match self.person.way {
            Some((_, at, room)) => (at, room),
            None => (party, self.data(party).own_room()?),
        };
        let is_left = self.person.way.is_none() && self.person.left == Some((party, room));
        (at == party && !is_left).then_some(room)
    }

    pub(super) fn wants_no_more(&mut self, activity: (Party, u64)) {
        self.person.wants.take_if(|wanted| *wanted == activity);
    }

    /// The page that is open leaves the middle of the room.
    pub(super) fn puts_away(&mut self) {
        if let Some(page) = self.window.page().filter(|page| page.on_canvas) {
            self.wants_no_more((party_of(page.activity.party), page.activity.id));
        }
    }

    /// What the user sees happen: a question is there or gone, and a page is in the
    /// middle of the room. What they asked for is not asked for any more when they
    /// have it.
    pub(super) fn sees(&mut self, state: &ShellState) {
        let asks = match &state.prompt {
            Some(Prompt::Confirm(Confirm {
                action: ConfirmAction::OpenActivity(of),
                ..
            })) => Some((party_of(of.party), of.id)),
            _ => None,
        };
        let before = std::mem::replace(&mut self.person.asked, asks);
        // What they started is asked about in the window.
        if asks.is_some() && asks != before && self.person.started.take().is_some() {
            self.person.fills = None;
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
            // On the way the press has no effect yet, and they may think better of it.
            if is_asked_for && !self.is_on_the_way() {
                self.person.presses.page_came(self.person.wanted_at);
                self.wants_no_more(activity);
            }
        }
        self.person.front = in_front.map(|(number, ..)| number);
    }

    /// The user reads the question and says yes to what it names.
    pub(super) fn says_yes(&mut self) {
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
    pub(super) fn goes_straight(&mut self, command: &Command) -> Option<u64> {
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

    /// A page that opened now is one the user asked for.
    pub(super) fn is_wanted(&mut self, party: Party, (id, room): (u64, u64), plugin: &str) {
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
