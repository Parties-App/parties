//! The window the tests of this file are about.

use std::{
    sync::{Arc, Mutex},
    time::Instant,
};

use parties_ui::{
    Command, ShellModel,
    fixtures::{self, FixtureCore, Pictures},
    model::{KeyAsker, KeyRequest, KeyTouch, MissingKey, ShellState, TouchPhase},
    theme::motion::WORD_RESTS,
    view_model::Abilities,
};

use crate::common::Harness;

pub const LATER: &str = "key-request-dismiss";
pub const LINK: &str = "key-request-link";
/// The button of the hardware key in its row on the Keys page.
pub const ROW: &str = "key-3-link";
pub const REMOVE: &str = "key-3-remove";

/// The party, with the card in a state of `fixtures::KEY_REQUESTS`.
pub fn party(state: &str) -> ShellState {
    fixtures::glass_key_request(&Pictures::none(), state).expect("a state of the card")
}

/// The Keys page, with the row in one of them.
pub fn keys_page(state: &str) -> ShellState {
    let page = fixtures::glass_key_missing(&Pictures::none(), state);
    let mut page = page.expect("a state of the row");
    // A shortcut that is being recorded takes every key.
    page.hotkeys.capturing = None;
    page
}

/// A window that answers as the fixture does, writes down what it was asked,
/// and whose timers go by a clock of the test.
pub struct Asked {
    pub shell: Harness,
    log: Arc<Mutex<Vec<Command>>>,
    clock: Instant,
}

impl Asked {
    pub fn on(state: ShellState) -> Self {
        let log = Arc::new(Mutex::new(Vec::new()));
        let (sent, core) = (Arc::clone(&log), Mutex::new(FixtureCore::new()));
        let model = ShellModel::with_handler(
            state,
            Arc::new(move |model: &ShellModel, command| {
                sent.lock().unwrap().push(command.clone());
                let mut state = model.snapshot();
                core.lock().unwrap().handle(&mut state, command);
                model.apply(state);
            }),
        );
        // As on a platform that can share: the voice block has the Stream
        // button, and its menu opens over the card.
        model.set_abilities(Abilities::ALL);
        let mut shell = Harness::on_model(model, false);
        let clock = Instant::now();
        shell.tree.set_timer_clock(Some(clock));
        shell.pass();
        Self { shell, log, clock }
    }

    /// What was asked of the core since the last time.
    pub fn sent(&self) -> Vec<Command> {
        std::mem::take(&mut *self.log.lock().unwrap())
    }

    /// The moment is over in which a button that changed takes no press.
    pub fn rest(&mut self) {
        self.clock += WORD_RESTS;
        self.shell.tree.set_timer_clock(Some(self.clock));
        self.shell.tree.tick_timers_at(self.clock);
        self.shell.pass();
    }

    /// Puts the keyboard on the element with `id`, by Tab.
    pub fn tab_to(&mut self, id: &str) {
        const MOST: usize = 60;
        for _ in 0..MOST {
            self.shell.key("Tab");
            if self.shell.focused().as_deref() == Some(id) {
                return;
            }
        }
        panic!("Tab does not go to {id}");
    }

    pub fn word(&mut self, button: &str) -> String {
        word(&mut self.shell, button)
    }

    pub fn card(&self) -> Option<KeyRequest> {
        self.shell.model.snapshot().key_request
    }

    pub fn row(&self) -> Option<MissingKey> {
        let keys = self.shell.model.snapshot().keys.keys;
        keys.into_iter().find_map(|key| key.missing)
    }

    /// The touch is at another point, as the core says it.
    pub fn touch(&mut self, touch: KeyTouch) {
        change(&mut self.shell, |state| {
            let card = state.key_request.iter_mut().map(|card| &mut card.touch);
            let rows = state.keys.keys.iter_mut();
            let rows = rows.filter_map(|key| Some(&mut key.missing.as_mut()?.touch));
            card.chain(rows).for_each(|shown| *shown = touch);
        });
    }
}

/// The words on a button.
pub fn word(shell: &mut Harness, button: &str) -> String {
    let nodes = crate::common::audit::nodes(&shell.tree);
    let on_it = |index: &usize| crate::common::audit::is_in(&nodes, *index, button);
    let mut texts = (0..nodes.len()).filter(on_it);
    let text = texts.find_map(|index| nodes[index].text.clone());
    text.unwrap_or_else(|| panic!("no words on {button}"))
}

/// The core changes the state.
pub fn change(shell: &mut Harness, by: impl FnOnce(&mut ShellState)) {
    let mut state = shell.model.snapshot();
    by(&mut state);
    shell.model.apply(state);
    shell.pass();
}

pub const ASKED: KeyTouch = KeyTouch {
    phase: TouchPhase::Asked(KeyAsker::System),
    failed: false,
};

pub const FAILED: KeyTouch = KeyTouch {
    phase: TouchPhase::Ready,
    failed: true,
};
