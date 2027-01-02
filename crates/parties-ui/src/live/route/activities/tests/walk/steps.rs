//! The steps of a walk: which comes next, and what the parties do and say. What they
//! say comes late and in any order, and some of it never.

use super::super::page::reconnecting;
use super::super::party::give_page;
use super::*;
use crate::live::effect::{JoinEnd, RoomJoin};
use crate::live::route::sessions_changed;
use crate::live::view::PageEnd;
use crate::model::{PageNumber, StreamSource, UserId};
use parties_core::{ConnectionState, PluginPageEnd};

const OTHER_MAKER: &str = "Somebody Else";
const ROOMS: [u64; 2] = [LOBBY, STUDIO];

/// What happens at one step.
#[derive(Clone, Debug)]
pub(super) enum Step {
    /// The user does this.
    Do(Command),
    /// The next of what the parties have to say that is on its way, or a later one.
    Comes(u64),
    /// An activity begins that somebody else started.
    Begins(Party, &'static str, u64),
    /// One ends, and the word of who ended it comes before that, after it or never.
    Ends(Party, u64, Option<bool>),
    /// The plugin has another code, or the same by another maker.
    Becomes(Party, &'static str, Becomes),
    MayUse(Party, bool),
    Loses(Party),
    IsBack(Party),
    /// The user is in the party by another session.
    Anew(Party),
    /// The task that runs the page says how far it is, or what said so of an older
    /// page comes late.
    Stands(u64, PageStage),
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Becomes {
    Newer,
    OfAnother,
    /// It does not run for now.
    Nothing,
}

/// What a party says later.
#[derive(Clone, Debug)]
pub(super) enum Late {
    Joined(u32, bool),
    IsIn(Party, Option<u64>),
    Started(bool),
    Begins(Party, v2::Activity),
}

impl Walk {
    fn one_of<T: Clone>(&mut self, of: &[T]) -> T {
        of[usize::try_from(self.dice.throw(of.len() as u64)).unwrap()].clone()
    }

    fn party(&mut self) -> Party {
        self.one_of(&[0, 1])
    }

    pub(super) fn data(&mut self, party: Party) -> &mut PartyData {
        &mut self.window.sources.sessions[party].data
    }

    /// The party in front, or any where none is.
    pub(super) fn in_front(&mut self) -> Party {
        let front = self.window.view.front;
        let front = front.map(|id| party_of(PartyId(id)));
        front.unwrap_or_else(|| self.party())
    }

    /// An activity of a party: mostly one that runs.
    fn activity(&mut self, party: Party) -> u64 {
        let activities = self.data(party).plugins.activities.values();
        let mut ids: Vec<u64> = activities.map(|one| one.id).collect();
        ids.push(1 + self.dice.throw(6));
        self.one_of(&ids)
    }

    /// The page that is open, or the one before.
    fn number(&mut self) -> PageNumber {
        let before = u64::from(self.dice.hits(15));
        PageNumber(self.last.saturating_sub(before))
    }

    pub(super) fn next(&mut self) -> Step {
        let front = self.in_front();
        let party = self.party();
        let about = |command| Step::Do(Command::Activities(command));
        // Who is asked something answers, as a rule.
        if self.window.view.prompt.is_some() && self.dice.hits(40) {
            return Step::Do(Command::AcceptPrompt);
        }
        match self.dice.throw(100) {
            0..18 => {
                let of = if self.dice.hits(85) { front } else { party };
                let id = self.activity(of);
                about(ActivityCommand::Open(ActivityRef {
                    party: id_of(of),
                    id,
                }))
            }
            18..21 => about(ActivityCommand::Close(self.number())),
            21..26 => about(ActivityCommand::OpenAgain {
                page: self.number(),
                anyway: self.dice.hits(30),
            }),
            26..27 => Step::Do(Command::AcceptPrompt),
            27..29 => Step::Do(Command::CancelPrompt),
            29..37 => about(ActivityCommand::Start {
                party: id_of(front),
                room: RoomId(self.own_room(front)),
                plugin: self.one_of(&PLUGINS).to_owned(),
            }),
            37..52 => {
                let source = StreamSource::Screen;
                let room = RoomId(self.one_of(&ROOMS));
                let does = [
                    Command::ShowView(View::Party(id_of(party))),
                    Command::ShowView(View::Party(id_of(front))),
                    Command::ShowView(View::Party(id_of(front))),
                    Command::ShowView(View::Home),
                    Command::ShowChat,
                    Command::ShowRoom,
                    Command::ShowRoom,
                    Command::ShowRoom,
                    Command::JoinRoom(room),
                    Command::JoinRoom(room),
                    Command::LeaveRoom,
                    Command::WatchStream(UserId(SHARER), source),
                    Command::WatchStream(UserId(SHARER), source),
                    Command::CloseStream,
                ];
                Step::Do(self.one_of(&does))
            }
            52..74 => Step::Comes(self.dice.throw(3)),
            74..80 => Step::Begins(party, self.one_of(&PLUGINS), self.one_of(&ROOMS)),
            80..83 => {
                let word = self.one_of(&[None, Some(true), Some(false)]);
                Step::Ends(party, self.activity(party), word)
            }
            83..86 => {
                let becomes = [Becomes::Newer, Becomes::OfAnother, Becomes::Nothing];
                Step::Becomes(party, self.one_of(&PLUGINS), self.one_of(&becomes))
            }
            86..88 => Step::MayUse(party, self.dice.hits(80)),
            88..89 => Step::Loses(party),
            89..91 => Step::IsBack(party),
            91..92 => Step::Anew(party),
            _ => Step::Stands(self.number().0, self.stage()),
        }
    }

    /// The channel the user is in there, or mostly so.
    fn own_room(&mut self, party: Party) -> u64 {
        let any = self.one_of(&ROOMS);
        let own = self.data(party).own_room();
        own.filter(|_| self.dice.hits(90)).unwrap_or(any)
    }

    fn stage(&mut self) -> PageStage {
        let over = |end| PageStage::Over(PageEnd::Page(end));
        self.one_of(&[
            PageStage::GettingReady {
                done: 50,
                waits: false,
            },
            PageStage::Open,
            PageStage::Open,
            PageStage::Away,
            over(PluginPageEnd::NoAnswer),
            over(PluginPageEnd::Updated),
            over(PluginPageEnd::ActivityEnded),
            over(PluginPageEnd::NotAllowed),
            over(PluginPageEnd::Closed),
        ])
    }

    pub(super) fn happens(&mut self, step: Step) {
        let before = self.window.sources.sessions.clone();
        let mut outcomes = Vec::new();
        self.comes = matches!(step, Step::Comes(_));
        match step {
            Step::Do(command) => return self.does(command),
            Step::Comes(at) => {
                let at = usize::try_from(at).unwrap();
                if at < self.late.len() {
                    let late = self.late.remove(at);
                    outcomes.extend(self.comes(late));
                }
            }
            Step::Begins(party, plugin, room) => {
                let begins = self.begins(party, (plugin, room), JONAS);
                self.adds(party, begins);
            }
            Step::Ends(party, id, word) => {
                let activities = &self.data(party).plugins.activities;
                let Some(activity) = activities.get(id).map(|one| v2::Activity::clone(one)) else {
                    return;
                };
                let ended = Outcome::ActivityEnded {
                    session: self.window.sources.sessions[party].key,
                    activity: activity.into(),
                    by: self.one_of(&[ME, JONAS]),
                };
                if word == Some(true) {
                    self.window.outcome(ended.clone());
                }
                let rest = self.running(party, |one| one.id != id);
                run(self.data(party), rest);
                outcomes.extend((word == Some(false)).then_some(ended));
            }
            Step::Becomes(party, plugin, becomes) => self.becomes(party, plugin, becomes),
            Step::MayUse(party, may) => {
                let change = if may { allow } else { forbid };
                change(self.data(party), Permissions::USE_ACTIVITIES);
            }
            Step::Loses(party) => {
                let data = self.data(party);
                data.connection = reconnecting();
                people(data, &[]);
            }
            Step::IsBack(party) => {
                let data = self.data(party);
                if !data.connection.is_connected() {
                    data.connection = ConnectionState::Connected;
                    let room = data.voice.channel_id;
                    self.late.push(Late::IsIn(party, room));
                }
            }
            Step::Anew(party) => {
                self.sessions += 1;
                let sources = &mut self.window.sources;
                let before = sources.sessions[party].key;
                sources.sessions[party].key = SessionKey(self.sessions);
                sources.microphone.take_if(|key| *key == before);
            }
            Step::Stands(page, stage) => outcomes.push(Outcome::ActivityPage {
                page: PageNumber(page),
                stage,
            }),
        }
        let (view, sources) = (&mut self.window.view, &self.window.sources);
        let effects = sessions_changed(view, &before, sources, NOW);
        self.window.finish(effects);
        for outcome in outcomes {
            self.window.outcome(outcome);
        }
    }

    fn running(
        &mut self,
        party: Party,
        keeps: impl Fn(&v2::Activity) -> bool,
    ) -> Vec<v2::Activity> {
        let activities = self.data(party).plugins.activities.values();
        let activities = activities.map(|one| v2::Activity::clone(one));
        activities.filter(keeps).collect()
    }

    fn begins(&mut self, party: Party, (plugin, room): (&str, u64), by: u64) -> v2::Activity {
        self.ids[party] += 1;
        activity(self.ids[party], plugin, room, by)
    }

    fn adds(&mut self, party: Party, activity: v2::Activity) {
        let mut rows = self.running(party, |_| true);
        rows.push(activity);
        run(self.data(party), rows);
    }

    pub(super) fn becomes(&mut self, party: Party, plugin: &'static str, becomes: Becomes) {
        let data = self.data(party);
        let running = std::sync::Arc::make_mut(&mut data.plugins.running);
        let before = running.get(plugin).and_then(|one| code_of(one));
        if matches!(becomes, Becomes::Nothing) {
            running.remove(plugin);
            return;
        }
        if before.is_none() {
            add(&mut data.plugins, (plugin, plugin, "Cards"), false);
        }
        let maker = before.and_then(|code| self.makers.get(&(party, code)).copied());
        let (code, maker) = match (becomes, before, maker) {
            (Becomes::OfAnother, Some(code), Some(MAKER)) => (code, OTHER_MAKER),
            (Becomes::OfAnother, Some(code), _) => (code, MAKER),
            (_, _, maker) => {
                self.codes += 1;
                (self.codes, maker.unwrap_or(MAKER))
            }
        };
        self.makers.insert((party, code), maker);
        give_page(self.data(party), plugin, code, maker);
    }

    fn comes(&mut self, late: Late) -> Option<Outcome> {
        match late {
            Late::Joined(number, is_in) => {
                let result = if is_in { Ok(()) } else { Err(denied()) };
                Some(Outcome::JoinVoice(JoinEnd { number, result }))
            }
            Late::IsIn(party, room) => {
                let data = self.data(party);
                data.voice.channel_id = room;
                if data.connection.is_connected() {
                    let me = room.map(|room| (MY_SESSION, ME, room));
                    let rows: Vec<_> = me.into_iter().chain([(71, JONAS, LOBBY)]).collect();
                    people(data, &rows);
                }
                let sources = &mut self.window.sources;
                let key = sources.sessions[party].key;
                if room.is_some() {
                    sources.microphone = Some(key);
                } else {
                    sources.microphone.take_if(|its| *its == key);
                }
                None
            }
            Late::Started(has_begun) => {
                if self.window.asked.is_empty() {
                    return None;
                }
                let ask = self.window.asked.remove(0);
                let PluginCall::StartActivity(start) = ask.call else {
                    return None;
                };
                let result = if has_begun { Ok(()) } else { Err(denied()) };
                let (session, done) = (ask.session, PluginDone::ActivityStarted(start, result));
                let answer = PluginAnswer { session, done };
                Some(Outcome::Plugins(Box::new(answer)))
            }
            Late::Begins(party, activity) => {
                self.adds(party, activity);
                None
            }
        }
    }

    /// What the window asked of the client. The parties answer later and in any
    /// order, and not all of it.
    pub(super) fn takes_effects(&mut self) {
        for effect in std::mem::take(&mut self.window.effects) {
            match effect {
                Effect::SaveSettings(settings) => self.window.sources.client.settings = *settings,
                Effect::JoinVoice(RoomJoin {
                    number,
                    party,
                    channel,
                    ..
                }) => {
                    let party = party_of(PartyId(party));
                    let other = 1 - party;
                    let is_in = self.dice.hits(85);
                    let mut says = vec![Late::Joined(number, is_in)];
                    if is_in {
                        says.push(Late::IsIn(party, Some(channel)));
                        says.push(Late::IsIn(other, None));
                    }
                    self.late.extend(says);
                }
                Effect::LeaveVoice { party, .. } => {
                    let party = party_of(PartyId(party));
                    self.late.push(Late::IsIn(party, None));
                }
                _ => {}
            }
        }
    }

    /// The party is asked for what the user started last.
    pub(super) fn is_to_start(&mut self, party: Party) {
        let Some((_, room, plugin)) = self.person.started.last().cloned() else {
            return;
        };
        let has_begun = self.dice.hits(85);
        let mut says = vec![Late::Started(has_begun)];
        if has_begun {
            let activity = self.begins(party, (&plugin, room), ME);
            says.push(Late::Begins(party, activity));
        }
        if self.dice.hits(50) {
            says.reverse();
        }
        self.late.extend(says);
    }
}
