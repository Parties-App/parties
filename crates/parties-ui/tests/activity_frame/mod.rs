//! The frame of the page of an activity in a window that is on no screen, and a
//! page in it that a test draws.

// Every test binary uses a different part of this module.
#![allow(dead_code)]

use std::{
    sync::{Arc, Mutex},
    time::Instant,
};

use crate::common::Harness;
use parties_plugin_api::page::{Action, Weight};
use parties_ui::{
    Command, ShellModel,
    commands::ActivityCommand,
    components::plugin_page::{PageBoard, PageGiven, PageTurns},
    fixtures::{
        Pictures,
        activities::pages::{glass_activity_page, page_stands},
        plugin_pages::Thing,
    },
    model::{PageNumber, PageStands, ShellState},
    theme::metrics::{WINDOW_MIN_HEIGHT, WINDOW_MIN_WIDTH},
};

pub const SMALL: (u32, u32) = (WINDOW_MIN_WIDTH, WINDOW_MIN_HEIGHT);
pub const LARGE: (u32, u32) = (1440, 900);

pub fn page(stands: PageStands) -> ShellState {
    glass_activity_page(&Pictures::none(), stands)
}

/// The stand with this short name.
pub fn stand(name: &str) -> PageStands {
    let mut all = page_stands().into_iter();
    all.find(|(its, _)| *its == name).expect("a stand").1
}

pub fn number(shell: &Harness) -> PageNumber {
    let page = shell.model.snapshot().activities.page;
    page.expect("a page").number
}

/// A window that writes down what it is asked about activities and does none of
/// it.
pub fn listening(
    state: ShellState,
    size: (u32, u32),
) -> (Harness, Arc<Mutex<Vec<ActivityCommand>>>) {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let log = asked.clone();
    let handler = move |_: &ShellModel, command| {
        if let Command::Activities(command) = command {
            log.lock().unwrap().push(command);
        }
    };
    let model = ShellModel::with_handler(state, Arc::new(handler));
    (Harness::on_model_in(model, false, size), asked)
}

pub fn taken<T>(from: &Mutex<Vec<T>>) -> Vec<T> {
    std::mem::take(&mut *from.lock().unwrap())
}

/// A page with a button and a field, and what it is told.
pub fn drawn(shell: &mut Harness) -> Arc<Mutex<Vec<Action>>> {
    let root = Thing::column("root").filling().holding([
        Thing::button("go", Weight::Primary, "Go"),
        Thing::field("say", "Say", ""),
    ]);
    drawn_as(shell, root)
}

/// The same of any page.
pub fn drawn_as(shell: &mut Harness, root: Thing) -> Arc<Mutex<Vec<Action>>> {
    let acted = Arc::new(Mutex::new(Vec::new()));
    let log = acted.clone();
    // The time of its turns stands still: all is drawn at once.
    let now = Instant::now();
    let given = PageGiven {
        time: Arc::new(|| Some(1)),
        texts: Arc::new(parties_ui::fixtures::plugin_pages::Told::default()),
        touch: false,
        acts: Arc::new(move |action| {
            log.lock().unwrap().push(action);
            true
        }),
    };
    let board = PageBoard::among(given, &PageTurns::by(move || now));
    board.show(&root.page());
    shell.model.set_page_board(Some((number(shell), board)));
    shell.pass();
    shell.pass();
    acted
}

/// How the page of this window stands from now on. The page has its turns.
pub fn stands(shell: &mut Harness, stands: PageStands) {
    let mut state = shell.model.snapshot();
    state.activities.page.as_mut().expect("a page").stands = stands;
    shell.model.apply(state);
    for _ in 0..4 {
        shell.pass();
        shell.tree.tick_timers_at(Instant::now());
    }
}

pub fn focus(shell: &mut Harness, id: &str) {
    let element = shell.tree.get_element_by_id_mut(id);
    element.expect("it is there").focus();
    shell.pass();
}
