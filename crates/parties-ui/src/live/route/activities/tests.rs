//! The lines of the activities and their menus, on sources made by hand.

use parties_perm::Permissions;

use super::super::super::effect::{Outcome, PluginAnswer, PluginDone};
use super::super::super::project::project;
use super::super::super::testing::plugins::{MUSIC, POKER};
use super::super::super::testing::{JONAS, LOBBY, ME, MY_SESSION, NOW, data, party_data, session};
use super::super::super::view::TimedToast;
use super::super::{
    note_place, pages_upkeep, rooms_upkeep, route as route_any, settle, stream_upkeep,
    write_through,
};
use super::*;
use crate::commands::Command;
use crate::model::{Activities, ActivityMenu, ActivityRow, ActivityStanding, ShellState, View};

mod ending;
mod lines;
mod menu;
mod page;
mod page_beside;
mod page_ends;
mod page_on_screen;
mod page_trust;
mod page_way;
mod party;
mod presses;
mod starting;
mod walk;

use self::party::{
    STUDIO, activity, add, allow, forbid, forbid_in, people, run, saying, with_activities,
};

/// The window on the voice channel the user is in.
struct Window {
    view: ViewState,
    sources: Sources,
    /// What was asked for and is not answered.
    asked: Vec<PluginAsk>,
    /// What else was asked of the client, in turn.
    effects: Vec<Effect>,
    now: i64,
}

/// Something that becomes of a window.
type Happens = fn(&mut Window);

impl Window {
    fn open() -> Self {
        Self::on(with_activities())
    }

    fn on(sources: Sources) -> Self {
        let mut view = ViewState::new(true, "Mila");
        view.front = Some(1);
        view.view = View::Party(PartyId(1));
        let asked = Vec::new();
        let mut window = Self {
            view,
            sources,
            asked,
            effects: Vec::new(),
            now: NOW,
        };
        window.go(Command::ShowRoom);
        window
    }

    /// The party says something else from now on, and a turn is made of it.
    fn party(&mut self, change: impl FnOnce(&mut PartyData)) {
        change(data(&mut self.sources));
        self.finish(Vec::new());
    }

    /// A turn: a command, and what every turn ends with.
    fn go(&mut self, command: Command) {
        let effects = route_any(&mut self.view, &self.sources, command, self.now);
        self.finish(effects);
    }

    fn press(&mut self, command: ActivityCommand) {
        self.go(Command::Activities(command));
    }

    fn finish(&mut self, mut effects: Vec<Effect>) {
        // In the order of the driver.
        write_through(&mut self.sources, &effects);
        effects.extend(pages_upkeep(&mut self.view, &self.sources));
        stream_upkeep(&mut self.view, &self.sources);
        rooms_upkeep(&mut self.view, &self.sources, self.now);
        for effect in effects {
            match effect {
                Effect::Plugins(ask) => self.asked.push(*ask),
                effect => self.effects.push(effect),
            }
        }
    }

    fn start(&mut self, plugin: &str) {
        self.press(ActivityCommand::Start {
            party: PartyId(1),
            room: RoomId(LOBBY),
            plugin: plugin.to_owned(),
        });
    }

    /// Takes the start that is not answered: there is one, and no other ask.
    fn asked_start(&mut self) -> (SessionKey, ActivityStartAsk) {
        assert_eq!(self.asked.len(), 1, "{:?}", self.asked);
        let ask = self.asked.remove(0);
        match ask.call {
            PluginCall::StartActivity(start) => (ask.session, start),
            other => panic!("not a start: {other:?}"),
        }
    }

    /// The same of an end.
    fn asked_end(&mut self) -> (SessionKey, ActivityEnd) {
        assert_eq!(self.asked.len(), 1, "{:?}", self.asked);
        let ask = self.asked.remove(0);
        match ask.call {
            PluginCall::EndActivity(end) => (ask.session, end),
            other => panic!("not an end: {other:?}"),
        }
    }

    fn done(&mut self, session: SessionKey, done: PluginDone) {
        let answer = Outcome::Plugins(Box::new(PluginAnswer { session, done }));
        let effects = settle(&mut self.view, &self.sources, answer, self.now);
        self.finish(effects);
    }

    fn answers_start(&mut self, result: Result<(), RequestError>) {
        let (session, start) = self.asked_start();
        self.done(session, PluginDone::ActivityStarted(start, result));
    }

    /// The window remembers where it is, as at the end of every turn.
    fn notes_the_place(&mut self) {
        let state = self.state();
        note_place(&mut self.view, &self.sources, &state);
    }

    fn state(&self) -> ShellState {
        project(&self.sources, &self.view, self.now)
    }

    fn shown(&self) -> Activities {
        self.state().activities
    }

    fn menu(&self) -> ActivityMenu {
        self.shown().menu.expect("the menu is open")
    }

    /// The row of a plugin in the menu.
    fn row(&self, plugin: &str) -> ActivityRow {
        let rows = self.menu().rows;
        let mut rows = rows.into_iter().filter(|row| row.plugin == plugin);
        rows.next().expect("it has a row")
    }

    fn stands(&self, plugin: &str) -> (ActivityStanding, String) {
        let row = self.row(plugin);
        (row.standing, row.line)
    }

    fn notices(&self) -> Vec<String> {
        let texts = self.view.toasts.iter();
        texts
            .map(|toast: &TimedToast| toast.toast.text.clone())
            .collect()
    }
}

fn of_party(id: u64) -> ActivityRef {
    ActivityRef {
        party: PartyId(1),
        id,
    }
}

fn denied() -> RequestError {
    RequestError::PermissionDenied {
        missing: Permissions::EMPTY,
        rule: None,
        message: "words of a server".to_owned(),
    }
}
