//! Turns as the driver makes them, for tests without one.

use super::NOW;
use crate::live::effect::Effect;
use crate::live::project::project;
use crate::live::route::{pages_upkeep, take_in};
use crate::live::source::Sources;
use crate::live::view::{Owned, ViewState};
use crate::model::ShellState;

/// What the toolkit holds of the fields and no turn has taken yet.
#[derive(Clone, Debug, Default)]
pub struct Toolkit(Option<(Owned, Owned)>);

impl Toolkit {
    /// The user types. That starts no turn: the next one takes it, whatever it
    /// is about.
    pub fn types(&mut self, view: &ViewState, sources: &Sources, change: impl FnOnce(&mut Owned)) {
        let (_, now) = self.0.get_or_insert_with(|| {
            let shown = Owned::of(&project(sources, view, NOW));
            (shown.clone(), shown)
        });
        change(now);
    }

    /// What the turn begins with, before its input is looked at.
    pub fn take_in(&mut self, view: &mut ViewState, sources: &Sources) {
        let (mut seen, now) = self.0.take().unwrap_or_else(|| {
            let shown = Owned::of(&project(sources, view, NOW));
            (shown.clone(), shown)
        });
        take_in(view, sources, &mut seen, now);
    }

    /// A whole turn, and what its input asks for.
    pub fn turn(
        &mut self,
        view: &mut ViewState,
        sources: &mut Sources,
        input: impl FnOnce(&mut ViewState, &mut Sources) -> Vec<Effect>,
    ) -> Vec<Effect> {
        self.take_in(view, sources);
        let asked = input(view, sources);
        pages_upkeep(view, sources);
        asked
    }

    /// What the window shows once what was typed is taken: a look at it makes
    /// no turn that the test did not ask for.
    pub fn shown(&self, view: &ViewState, sources: &Sources) -> ShellState {
        let mut view = view.clone();
        self.clone().take_in(&mut view, sources);
        project(sources, &view, NOW)
    }
}
