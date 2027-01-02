//! The steps of a walk: which comes next, and what the parties do and say. What they
//! say comes late and in any order, and some of it never.

use super::super::page::reconnecting;
use super::super::party::give_page;
use super::*;
use crate::live::effect::{JoinEnd, RoomJoin};
use crate::live::route::{canvas_drawn, sessions_changed};
use crate::live::view::PageEnd;
use crate::model::{
    CanvasDrawn, Direction, PageNumber, StreamName, StreamSource, UserId, WholeScreen,
};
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
    /// So many seconds go by.
    Waits(i64),
    MayUse(Party, bool),
    Loses(Party),
    IsBack(Party),
    /// The user is in the party by another session.
    Anew(Party),
    /// Somebody else takes the user to another channel, or out of the one they are in.
    Moves(Party, Option<u64>),
    /// Back and Forward again, or the other way round.
    GoesRound(Direction),
    /// The window has room on its canvas for a page and pictures, or for one.
    HasRoom(bool),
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
    Plugins(PluginAnswer),
    Begins(Party, v2::Activity),
    /// The user ended it. The word of that comes before it is gone, or after.
    Ended(Party, u64, bool),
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
        match self.dice.throw(110) {
            0..18 => {
                let of = if self.dice.hits(85) { front } else { party };
                let id = self.activity(of);
                about(ActivityCommand::Open(ActivityRef {
                    party: id_of(of),
                    id,
                }))
            }
            18..21 => about(ActivityCommand::Close(self.number())),
            21..23 => {
                let party = id_of(front);
                let id = self.activity(front);
                about(ActivityCommand::End(ActivityRef { party, id }))
            }
            23..26 => about(ActivityCommand::OpenAgain {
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
            37..54 => {
                let stream = (UserId(self.one_of(&SHARERS)), StreamSource::Screen);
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
                    Command::WatchStream(stream.0, stream.1),
                    Command::WatchStream(stream.0, stream.1),
                    Command::AddStream(stream),
                    Command::AddStream(stream),
                    Command::LeaveStream(stream),
                    Command::PopOutStream(stream),
                    Command::ReturnStream(stream),
                    Command::ReturnStreams,
                    Command::GoBack,
                    Command::GoBack,
                    Command::GoBack,
                    Command::GoForward,
                    Command::SetFullscreen(Some(stream.into())),
                    Command::SetFullscreen(None),
                    Command::CloseStream,
                    Command::ChooseShare(StreamSource::Camera),
                    Command::CloseCameraMenu,
                    Command::CloseCameraMenu,
                    Command::JoinWithCode,
                    Command::CancelJoin,
                    Command::CancelJoin,
                ];
                Step::Do(match self.one_of(&does) {
                    // Its tile has that button and neither "Watch" nor "Add".
                    Command::WatchStream(..) | Command::AddStream(_) if self.is_apart(stream) => {
                        Command::ReturnStream(stream)
                    }
                    command => command,
                })
            }
            54..74 => Step::Comes(self.dice.throw(3)),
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
            92..93 => Step::Waits(self.dice.throw(6) as i64),
            93..95 => Step::HasRoom(self.dice.hits(50)),
            95..100 => Step::Stands(self.number().0, self.stage()),
            100..101 => Step::Moves(party, self.one_of(&[Some(LOBBY), Some(STUDIO), None])),
            101..106 => {
                let page = WholeScreen::Page(self.number());
                Step::Do(Command::SetFullscreen(Some(page)))
            }
            _ => Step::GoesRound(self.one_of(&[Direction::Back, Direction::Forward])),
        }
    }

    /// Whether the stream has a window of its own.
    fn is_apart(&self, (UserId(owner), _): StreamName) -> bool {
        let mut watched = self.window.view.watched.iter();
        watched.any(|it| it.owner == owner && it.popped_out)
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
        // Who looks at no party or has another dialog before them is on the way to no
        // page: nothing opens under that.
        let has_dialog = self.has_dialog && self.person.asked.is_none();
        if has_dialog || !matches!(self.window.view.view, View::Party(_)) {
            self.person.wants = None;
        }
        self.comes = matches!(step, Step::Comes(_));
        self.presses = matches!(step, Step::Do(_));
        match step {
            Step::Do(command) => return self.does(command),
            Step::GoesRound(first) => return self.goes_round(first),
            Step::Comes(at) => {
                let at = usize::try_from(at).unwrap();
                if at < self.late.len() {
                    let late = self.late.remove(at);
                    outcomes.extend(self.comes(late));
                    // The party may say both before the window looks.
                    let is_start = matches!(&outcomes[..], [outcome] if outcome.is_of_a_start());
                    let begins = self
                        .late
                        .iter()
                        .position(|it| matches!(it, Late::Begins(..)));
                    if let Some(begins) = begins.filter(|_| is_start && self.dice.hits(50)) {
                        let begins = self.late.remove(begins);
                        outcomes.extend(self.comes(begins));
                    }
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
                    self.says(ended.clone());
                }
                let rest = self.running(party, |one| one.id != id);
                run(self.data(party), rest);
                outcomes.extend((word == Some(false)).then_some(ended));
            }
            Step::Becomes(party, plugin, becomes) => self.becomes(party, plugin, becomes),
            Step::Waits(seconds) => self.window.now += seconds * 1000,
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
                // What they were about in the one before is over.
                self.person.wants.take_if(|(of, _)| *of == party);
            }
            Step::Moves(party, room) => self.moves(party, room),
            Step::HasRoom(holds_both) => {
                let drawn = CanvasDrawn {
                    holds_both,
                    ..CanvasDrawn::default()
                };
                canvas_drawn(&mut self.window.view, drawn);
            }
            Step::Stands(page, stage) => outcomes.push(Outcome::ActivityPage {
                page: PageNumber(page),
                stage,
            }),
        }
        if let Some((party, room)) = self.person.left
            && self.data(party).own_room() != Some(room)
        {
            self.person.left = None;
        }
        let (view, sources) = (&mut self.window.view, &self.window.sources);
        let effects = sessions_changed(view, &before, sources, self.window.now);
        self.window.finish(effects);
        for outcome in outcomes {
            self.says(outcome);
        }
    }

    /// The party says where the user is now, if it has them in a channel.
    fn moves(&mut self, party: Party, room: Option<u64>) {
        let data = self.data(party);
        if data.own_room().is_none() {
            return;
        }
        data.voice.channel_id = room;
        let me = room.map(|room| (MY_SESSION, ME, room));
        let rows: Vec<_> = me.into_iter().chain([(71, JONAS, LOBBY)]).collect();
        people(data, &rows);
    }

    /// The window hears of it.
    fn says(&mut self, outcome: Outcome) {
        if let Outcome::ActivityEnded {
            session,
            activity,
            by: ME,
        } = &outcome
        {
            self.ended.insert((*session, activity.id));
        }
        self.window.outcome(outcome);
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
                if self.person.way.is_some_and(|(press, ..)| press == number) {
                    self.person.way = None;
                    if !is_in {
                        self.person.wants = None;
                    }
                }
                self.window.sources.on_the_way = None;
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
            Late::Plugins(answer) => Some(Outcome::Plugins(Box::new(answer))),
            Late::Ended(party, id, says_first) => {
                let activities = &self.data(party).plugins.activities;
                let activity = v2::Activity::clone(activities.get(id)?);
                let ended = Outcome::ActivityEnded {
                    session: self.window.sources.sessions[party].key,
                    activity: activity.into(),
                    by: ME,
                };
                if says_first {
                    self.says(ended.clone());
                }
                let rest = self.running(party, |one| one.id != id);
                run(self.data(party), rest);
                (!says_first).then_some(ended)
            }
            Late::Begins(party, activity) => {
                self.adds(party, activity);
                None
            }
        }
    }

    /// What the window asked of the client. The parties answer later and in any
    /// order, and not all of it. Whether one was asked for a start.
    pub(super) fn takes_effects(&mut self) -> bool {
        for effect in std::mem::take(&mut self.window.effects) {
            match effect {
                Effect::JoinVoice(RoomJoin {
                    number,
                    party,
                    channel,
                    session,
                }) => {
                    self.window.sources.on_the_way = Some(session);
                    let party = party_of(PartyId(party));
                    self.person.way = Some((number, party, channel));
                    self.person.left = None;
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
                    self.person.way = None;
                    self.window.sources.on_the_way = None;
                    let party = party_of(PartyId(party));
                    self.late.push(Late::IsIn(party, None));
                }
                _ => {}
            }
        }
        let asked = std::mem::take(&mut self.window.asked);
        let has_started =
            (asked.iter()).any(|ask| matches!(ask.call, PluginCall::StartActivity(_)));
        for ask in asked {
            self.is_asked(ask);
        }
        has_started
    }

    /// A party is asked to start something or to end it.
    fn is_asked(&mut self, ask: PluginAsk) {
        let sessions = &self.window.sources.sessions;
        let party = sessions.iter().position(|one| one.key == ask.session);
        let party = party.expect("a session that is there");
        let goes = self.dice.hits(85);
        let result = if goes { Ok(()) } else { Err(denied()) };
        let (done, happens) = match ask.call {
            PluginCall::StartActivity(start) => {
                let begins = (&*start.plugin, start.room);
                let begins = goes.then(|| Late::Begins(party, self.begins(party, begins, ME)));
                (PluginDone::ActivityStarted(start, result), begins)
            }
            PluginCall::EndActivity(end) => {
                self.seen.ended += 1;
                let says_first = self.dice.hits(50);
                let ends = goes.then_some(Late::Ended(party, end.activity, says_first));
                (PluginDone::ActivityEnded(end, result), ends)
            }
            _ => return,
        };
        let session = ask.session;
        let mut says = vec![Late::Plugins(PluginAnswer { session, done })];
        says.extend(happens);
        if self.dice.hits(50) {
            says.reverse();
        }
        self.late.extend(says);
    }

    /// The user is being taken to a channel, or the party has not said yet that they
    /// are there.
    pub(super) fn is_on_the_way(&self) -> bool {
        let comes = |late: &Late| matches!(late, Late::Joined(..) | Late::IsIn(_, Some(_)));
        self.late.iter().any(comes)
    }
}
