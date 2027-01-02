//! The page of the plugins and what is asked for on it, on sources made by
//! hand.

use parties_core::{PluginList, RequestError};
use parties_proto::plugins::ListedPlugin;

use super::super::super::effect::Outcome;
use super::super::super::project::project;
use super::super::super::testing::plugins::{MUSIC, POKER, listed, running, with_plugins};
use super::super::super::testing::{LOBBY, NOW, data};
use super::super::{pages_upkeep, route, settle};
use super::*;
use crate::commands::Command;
use crate::model::{PartyId, PartyPlugins, PluginHead, PluginsState, ShellState};

mod adding;
mod adding_asks_anew;
mod adding_ends;
mod adding_fails;
mod adding_owner;
mod allowing;
mod changes;
mod channels;
mod list;
mod parties;
mod removing;
mod settings;

/// The page, as a window that opens it from the channels of the party has it.
struct Page {
    view: ViewState,
    sources: Sources,
    now: i64,
    /// What was asked for and is not answered.
    asked: Vec<PluginAsk>,
}

impl Page {
    /// Opened, and nothing answered.
    fn open(sources: Sources) -> Self {
        let mut view = ViewState::new(true, "Mila");
        view.front = Some(1);
        view.view = View::Party(PartyId(1));
        let mut page = Self {
            view,
            sources,
            now: NOW,
            asked: Vec::new(),
        };
        page.go(Command::ShowPartySettings(PartySettingsPage::Plugins));
        page
    }

    /// Opened by an owner whose party has these plugins.
    fn with(plugins: &[ListedPlugin]) -> Self {
        let mut page = Self::open(with_plugins(true));
        page.lists(plugins);
        page
    }

    /// A turn: a command, and what every turn ends with.
    fn go(&mut self, command: Command) -> Vec<Effect> {
        let effects = route(&mut self.view, &self.sources, command, self.now);
        self.finish(effects)
    }

    fn press(&mut self, command: PluginCommand) -> Vec<Effect> {
        self.go(Command::Plugins(command))
    }

    fn finish(&mut self, mut effects: Vec<Effect>) -> Vec<Effect> {
        effects.extend(pages_upkeep(&mut self.view, &self.sources));
        for effect in &effects {
            if let Effect::Plugins(ask) = effect {
                self.asked.push(PluginAsk::clone(ask));
            }
        }
        effects
    }

    /// A turn in which nothing came but what the sources say by now.
    fn turn(&mut self) {
        self.finish(Vec::new());
    }

    fn settle(&mut self, outcome: Outcome) {
        let effects = settle(&mut self.view, &self.sources, outcome, self.now);
        self.finish(effects);
    }

    fn done(&mut self, session: SessionKey, done: PluginDone) {
        let answer = PluginAnswer { session, done };
        self.settle(Outcome::Plugins(Box::new(answer)));
    }

    /// Takes the call that is not answered: there is one, and no other.
    fn only(&mut self) -> PluginAsk {
        assert_eq!(self.asked.len(), 1, "{:?}", self.asked);
        self.asked.remove(0)
    }

    /// Takes the change that is not answered; a list may be on its way too.
    fn change(&mut self) -> PluginAsk {
        let is_change = |ask: &PluginAsk| !matches!(ask.call, PluginCall::List(_));
        let place = self.asked.iter().position(is_change);
        self.asked
            .remove(place.unwrap_or_else(|| panic!("no change: {:?}", self.asked)))
    }

    /// The party answers the list that was asked for.
    fn list_answers(&mut self, result: Result<Vec<ListedPlugin>, RequestError>) {
        let is_list = |ask: &PluginAsk| matches!(ask.call, PluginCall::List(_));
        let place = self.asked.iter().position(is_list);
        let ask = self.asked.remove(place.expect("a list is asked for"));
        let PluginCall::List(whom) = ask.call else {
            unreachable!("a list");
        };
        let list = result.map(|plugins| PluginList {
            plugins,
            included: Vec::new(),
            is_reading_included: false,
            number: 1,
        });
        self.done(ask.session, PluginDone::Listed(whom, list));
    }

    fn lists(&mut self, plugins: &[ListedPlugin]) {
        self.list_answers(Ok(plugins.to_vec()));
    }

    /// So many seconds later, with the tick the view asked for if it is due.
    fn wait(&mut self, seconds: i64) {
        self.now += seconds * 1000;
        if self.view.next_expiry().is_some_and(|at| at <= self.now) {
            self.settle(Outcome::Tick);
        }
    }

    fn state(&self) -> ShellState {
        project(&self.sources, &self.view, self.now)
    }

    fn shown(&self) -> PartyPlugins {
        PartyPlugins::clone(&self.state().party_admin.plugins)
    }

    fn names(&self) -> Vec<String> {
        self.shown()
            .rows
            .iter()
            .map(|row| row.name.clone())
            .collect()
    }

    fn head(&self) -> PluginHead {
        self.shown().chosen.expect("a plugin is on show").head
    }

    fn toasts(&self) -> Vec<String> {
        let toasts = self.view.toasts.iter();
        toasts.map(|entry| entry.toast.text.clone()).collect()
    }
}

fn two() -> [ListedPlugin; 2] {
    [listed(MUSIC, "Music"), listed(POKER, "Poker")]
}

fn conflict() -> RequestError {
    RequestError::Conflict {
        message: "another package".to_owned(),
    }
}

fn is_list(ask: &PluginAsk) -> bool {
    matches!(ask.call, PluginCall::List(_))
}
