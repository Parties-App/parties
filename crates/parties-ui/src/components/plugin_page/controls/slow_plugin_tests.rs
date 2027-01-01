//! A person and a plugin at one board, and a slow line between them. What each of
//! them does is left to chance, the same in each run, and nobody really waits.
//!
//! The plugin hears things late and several at once, forgets some, has words of
//! its own, turns controls off and takes them away and brings them back. What must
//! hold for all that is section 5.7 of `docs/architecture/21-plugins.md`:
//!
//! - no letter goes for a page that had not caught up with it;
//! - once all has arrived and time has passed, each control is as the page says,
//!   but for letters the page never had;
//! - then nothing waits any more.

mod plugin;

use std::{
    collections::VecDeque,
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
};

use parties_plugin_api::page::Action;

use self::plugin::{FIELD, Nature, Plugin, Repeats, SLIDER, SWITCH, Said};
use super::*;
use crate::{
    components::plugin_page::{PageGiven, PageTurns, dice::Dice},
    fixtures::plugin_pages::Told,
};

/// Few, so that the person often comes back to a text there was before.
const LETTERS: [&str; 2] = ["a", "b"];
const STEPS: u64 = 60;
const SEEDS: u64 = 100;
/// The longest way to the plugin, and the longest back. With the first, all echoes
/// are there within the time a page that caught up is given.
const WAYS_MS: [u64; 2] = [2_000, 20_000];

/// What was written last, as long as it is there.
struct Written {
    text: String,
    number: u64,
    /// The page said the same since.
    is_repeated: bool,
    /// Enter was pressed since, and there was a page for that. It put its own there,
    /// even if that is the same.
    is_answered: bool,
}

/// Something that is on its way, and when it arrives.
type Line<T> = VecDeque<(u64, T)>;

struct Play {
    dice: Dice,
    now_ms: u64,
    clock: Arc<AtomicU64>,
    board: PageBoard,
    /// What the person just did, and whether that is taken.
    did: Arc<Mutex<Vec<Action>>>,
    is_taken: Arc<AtomicBool>,
    /// How many things the person did.
    number: u64,
    acts: Line<(u64, Action)>,
    pages: Line<Said>,
    plugin: Plugin,
    /// The page the board has, and when it is drawn.
    shown: Said,
    draws_at: Option<u64>,
    written: Option<Written>,
    /// Enter was pressed, and heard, since anything was written.
    is_entered: bool,
    /// The page that is not drawn yet has a word of its own for the field, or what
    /// can be taken for one.
    has_word: bool,
    /// The field was away, and what was done up to this can be taken for a word of
    /// the page.
    was_back_at: Option<u64>,
    holds: bool,
}

impl Play {
    fn new(nature: Nature, seed: u64) -> Self {
        let clock = Arc::new(AtomicU64::new(0));
        let (begun, goes_by) = (Instant::now(), Arc::clone(&clock));
        let turns =
            PageTurns::by(move || begun + Duration::from_millis(goes_by.load(Ordering::Relaxed)));
        let did: Arc<Mutex<Vec<Action>>> = Arc::default();
        let is_taken = Arc::new(AtomicBool::new(true));
        let (hears, takes) = (Arc::clone(&did), Arc::clone(&is_taken));
        let given = PageGiven {
            time: Arc::new(|| None),
            texts: Arc::new(Told::default()),
            touch: false,
            acts: Arc::new(move |action| {
                locked(&hears).push(action);
                takes.load(Ordering::Relaxed)
            }),
        };
        let plugin = Plugin::new(nature);
        let said = plugin.gave();
        let mut play = Self {
            dice: Dice(seed),
            now_ms: 0,
            clock,
            board: PageBoard::among(given, &turns),
            did,
            is_taken,
            number: 0,
            acts: VecDeque::new(),
            pages: VecDeque::new(),
            plugin,
            shown: said.clone(),
            draws_at: None,
            written: None,
            is_entered: false,
            has_word: false,
            was_back_at: None,
            holds: false,
        };
        play.board.show(&said.page());
        play.draws();
        play
    }

    fn run(mut self) {
        for _ in 0..STEPS {
            if self.dice.hits(25) {
                self.plugin.does(&mut self.dice, self.now_ms);
            } else {
                self.person_does();
            }
            // Often the next comes at once, and now and then after a long time.
            let most = [1, 300, 300, 3_000, 15_000][self.dice.throw(5) as usize];
            let ms = self.dice.throw(most);
            self.goes_on(ms);
        }
        if self.dice.hits(50) {
            self.is_cut_off();
        }
        // All of it arrives, and then the longest time there is goes by. A hand may
        // be there until then.
        self.goes_on(2 * WAYS_MS[1] + 1_000);
        if self.holds {
            self.board.lets_go(SLIDER);
        }
        self.goes_on(20_000);
        self.agrees();
    }

    fn arrives_at<T>(&mut self, way: fn(&Self) -> &Line<T>) -> u64 {
        let at = self.now_ms + self.dice.throw(self.plugin.nature.way_ms);
        way(self).back().map_or(at, |(last, _)| at.max(*last))
    }

    // The person.

    fn text(&self) -> Option<Signal<String>> {
        let is_drawn = self.board.board().shown().node(FIELD).is_some();
        let parts = self.board.field(FIELD).filter(|_| is_drawn);
        parts.map(|parts| parts.text)
    }

    fn person_does(&mut self) {
        let what = self.dice.throw(12);
        self.acts(|play| play.does(what));
    }

    /// The slider is turned off while the person moves it, and nothing comes after
    /// that.
    fn is_cut_off(&mut self) {
        self.acts(|play| {
            play.does(8);
            play.does(9);
        });
        self.plugin
            .turns_off_the_slider(&mut self.dice, self.now_ms);
    }

    fn acts(&mut self, does: impl FnOnce(&mut Self)) {
        let is_taken = !self.dice.hits(self.plugin.nature.refused);
        self.is_taken.store(is_taken, Ordering::Relaxed);
        does(self);
        let did = std::mem::take(&mut *locked(&self.did));
        for action in did.into_iter().filter(|_| is_taken) {
            self.number += 1;
            self.tells(action);
        }
    }

    fn does(&mut self, what: u64) {
        match what {
            0..=4 => self.writes(),
            5..=6 => self.enters(),
            7 => self.board.turned(&SWITCH.into()),
            8 => {
                self.board.holds(SLIDER);
                self.holds = true;
            }
            9..=10 if self.holds => {
                let along = self.dice.throw(ALONG as u64 + 1) as i32;
                self.board.moved(&SLIDER.into(), along);
            }
            11 if self.holds => {
                self.board.lets_go(SLIDER);
                self.holds = false;
            }
            _ => self.board.stepped(&SLIDER.into(), Way::Steps(1)),
        }
    }

    fn writes(&mut self) {
        let Some(signal) = self.text() else {
            return;
        };
        let mut text = signal.get_untracked();
        match self.dice.throw(8) {
            0..=4 => text.push_str(LETTERS[self.dice.throw(2) as usize]),
            5..=6 => drop(text.pop()),
            _ => text.clear(),
        }
        signal.set(text.clone());
        let typed = Typed {
            text: &text,
            is_phrase: false,
            is_new: false,
            is_taken_back: false,
        };
        self.board.typed(&FIELD.into(), &typed);
        self.written = Some(Written {
            text,
            number: self.number + 1,
            is_repeated: false,
            is_answered: false,
        });
        self.is_entered = false;
    }

    fn enters(&mut self) {
        if self.text().is_none() {
            return;
        }
        self.board.entered(&FIELD.into());
        self.is_entered |= self.is_taken.load(Ordering::Relaxed);
    }

    /// What waits already gives way to the next of its kind now and then, as it does
    /// for a plugin that is busy.
    fn tells(&mut self, action: Action) {
        let at = self.arrives_at(|play| &play.acts);
        let is_busy = self.dice.hits(50);
        match self.acts.back_mut() {
            Some((_, last)) if is_busy && action.replaces(&last.1) => *last = (self.number, action),
            _ => self.acts.push_back((at, (self.number, action))),
        }
    }

    // The board.

    fn shows(&mut self, mut said: Said) {
        let was_there = self.shown.is_there;
        if said.is_there && !was_there {
            self.written = None;
            self.was_back_at = Some(self.number);
        }
        let is_new = said.text != self.shown.text || !was_there;
        if said.repeats_up_to(self.was_back_at) {
            // A control that comes back begins anew, and takes an echo of before for a
            // word. Or for an echo of what was done since, and that is answered then.
            said.is_word = true;
            if is_new {
                self.was_back_at = Some(self.number);
            }
        }
        said.is_word |= self.shown.is_word && !is_new;
        let is_answer = self.is_answer(&said);
        // An answer that is there already has nothing to replace.
        let stands = self
            .text()
            .is_some_and(|signal| signal.get_untracked() == said.text);
        self.has_word |= said.is_word && is_new || is_answer && !stands;
        if let Some(written) = &mut self.written {
            written.is_repeated |= said.is_there && said.text == written.text;
            written.is_answered |= is_answer;
        }
        self.board.show(&said.page());
        self.shown = said;
        let later = [0, 0, 16, 100][self.dice.throw(4) as usize];
        self.draws_at.get_or_insert(self.now_ms + later);
    }

    fn draws(&mut self) {
        self.draws_at = None;
        self.board.board().begins_turn();
        self.board.board().ends_turn();
        let Some(signal) = self.text() else {
            self.written = None;
            self.holds = false;
            return;
        };
        let text = signal.get_untracked();
        let had_word = std::mem::take(&mut self.has_word);
        if had_word && text == self.shown.text {
            // It was replaced, even if the page repeated the same right after that.
            self.written = None;
        }
        let gone = self.written.take_if(|written| written.text != text);
        if let Some(written) = gone.filter(|_| !had_word) {
            let may_go =
                written.is_answered || self.is_answer(&self.shown) || self.has_caught_up(&written);
            assert!(may_go, "{:?} went for {text:?}", written.text);
        }
    }

    /// What is in the field was entered, and this has it empty or a word of its own
    /// there.
    fn is_answer(&self, said: &Said) -> bool {
        self.is_entered && (said.is_word || said.text.is_empty())
    }

    fn has_caught_up(&self, written: &Written) -> bool {
        if self.plugin.nature.is_faithful() && self.plugin.nature.way_ms == WAYS_MS[0] {
            // By what it knows, and not by what it says.
            self.shown.repeats >= written.number
        } else {
            written.is_repeated
        }
    }

    // The time.

    /// How long it is until a control settles.
    fn wait(&self) -> Option<Duration> {
        let board = self.board.board();
        board.controls.wait(board.turns.now())
    }

    /// The next moment something happens at, and no later than `end`.
    fn next_at(&self, end: u64) -> u64 {
        let settles = self
            .wait()
            .map(|wait| self.now_ms + wait.as_millis() as u64);
        let acts = self.acts.front().map(|(at, _)| *at);
        let pages = self.pages.front().map(|(at, _)| *at);
        let all = [settles, acts, pages, self.plugin.gives_at(), self.draws_at];
        all.into_iter().flatten().fold(end, u64::min)
    }

    fn goes_on(&mut self, ms: u64) {
        let end = self.now_ms + ms;
        loop {
            self.now_ms = self.next_at(end);
            self.clock.store(self.now_ms, Ordering::Relaxed);
            let now = self.now_ms;
            let is_now = |at: u64| at <= now;
            let mut is_idle = true;
            while let Some((_, (number, action))) = self.acts.pop_front_if(|(at, _)| is_now(*at)) {
                self.plugin.hears(&mut self.dice, now, number, action);
                is_idle = false;
            }
            if self.plugin.gives_at().is_some_and(is_now) {
                if let Some(said) = self.plugin.gives() {
                    let at = self.arrives_at(|play| &play.pages);
                    self.pages.push_back((at, said));
                }
                is_idle = false;
            }
            while let Some((_, said)) = self.pages.pop_front_if(|(at, _)| is_now(*at)) {
                self.shows(said);
                is_idle = false;
            }
            let is_due = self.wait() == Some(Duration::ZERO);
            if is_due || self.draws_at.is_some_and(is_now) {
                self.draws();
                assert_ne!(self.wait(), Some(Duration::ZERO), "it is due for good");
                is_idle = false;
            }
            if is_idle && self.now_ms == end {
                return;
            }
        }
    }

    /// Nobody does anything any more.
    fn agrees(&self) {
        assert_eq!(self.wait(), None, "a timer");
        let Some(signal) = self.text() else {
            return;
        };
        let said = &self.shown;
        let along = self.board.along(SLIDER).expect("a slider").get_untracked();
        let value = along as f32 / ALONG as f32 * 100.0;
        assert!((value - said.value).abs() < 0.1, "{value} {}", said.value);
        let is_on = self.board.is_on(SWITCH).expect("a switch").get_untracked();
        assert_eq!(is_on, said.is_on);
        let text = signal.get_untracked();
        if text == said.text {
            return;
        }
        let what = format!("{text:?} stays, and the page says {:?}", said.text);
        let written = self.written.as_ref().expect(&what);
        let may_stay =
            !self.plugin.nature.is_faithful() && !written.is_repeated && !self.is_answer(said);
        assert!(may_stay, "{what}");
    }
}

#[test]
fn nothing_is_lost_to_a_slow_plugin_and_in_the_end_the_page_is_right() {
    let fields = [
        (Repeats::Letters, true),
        (Repeats::Letters, false),
        (Repeats::Entered, true),
        (Repeats::Entered, false),
        (Repeats::Nothing, true),
    ];
    for (repeats, empties_after_enter) in fields {
        for way_ms in WAYS_MS {
            for (refused, forgotten) in [(0, 0), (20, 0), (0, 20)] {
                let nature = Nature {
                    repeats,
                    empties_after_enter,
                    way_ms,
                    refused,
                    forgotten,
                };
                for seed in 0..SEEDS {
                    let play = || Play::new(nature, seed).run();
                    if let Err(panic) = std::panic::catch_unwind(play) {
                        eprintln!("seed {seed} of {nature:?}");
                        std::panic::resume_unwind(panic);
                    }
                }
            }
        }
    }
}
