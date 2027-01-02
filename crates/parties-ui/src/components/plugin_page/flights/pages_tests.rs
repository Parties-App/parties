//! Pages that share the air, held to what they may have of it: they change at
//! random, with few and with many things, go to another scene and come back, are
//! hidden and seen again. Each has its turn without a window.

use std::{
    collections::{BTreeMap, HashMap},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use parties_plugin_api::page::{Curve, Motion};

use super::{
    super::{
        PageGiven, PageTurns,
        board::{PageBoard, locked},
        dice::Dice,
    },
    Course, air,
};
use crate::fixtures::plugin_pages::{Thing, Told};

const SEEDS: u64 = 12;
const STEPS: u32 = 60;
const PAGES: u64 = 3;

/// What a page says of one thing.
#[derive(Clone, Copy, Debug)]
struct Said {
    scene: usize,
    x: f32,
    opacity: f32,
    ms: Option<u16>,
}

/// A page with its board.
struct One {
    board: PageBoard,
    said: BTreeMap<usize, Said>,
    /// How many nodes stand beside the things.
    beside: usize,
    is_seen: bool,
    /// As it was after the last turn.
    had: HashMap<Arc<str>, Course>,
}

impl One {
    fn nodes(&self) -> usize {
        // The root, two scenes, and what is in none.
        self.said.len() + self.beside + 3
    }

    fn page(&self) -> Thing {
        let scene = |number: usize| {
            let things = self.said.iter().filter(|(_, said)| said.scene == number);
            let things = things.map(|(key, said)| {
                let thing = Thing::stack(format!("thing {key}")).at(said.x, 50.0);
                let thing = thing.styled(|style| {
                    style.opacity = said.opacity;
                    style.motion = said.ms.map(|ms| Motion {
                        ms,
                        delay_ms: 0,
                        curve: Curve::Linear,
                    });
                });
                thing.sized(10.0, 10.0)
            });
            Thing::scene(format!("scene {number}"), 400.0, 300.0).holding(things)
        };
        let beside = (0..self.beside).map(|at| Thing::stack(format!("beside {at}")));
        let all = [scene(0), scene(1)].into_iter().chain(beside);
        Thing::stack("root").holding(all)
    }

    fn courses(&self) -> HashMap<Arc<str>, Course> {
        locked(&self.board.board().flights.all).things.clone()
    }
}

struct All {
    dice: Dice,
    clock: Arc<Mutex<Instant>>,
    pages: Vec<One>,
    /// How often something set off, and how often nothing could.
    set_off: u32,
    stood: u32,
}

impl All {
    fn new(seed: u64) -> Self {
        let clock = Arc::new(Mutex::new(Instant::now()));
        let goes_by = Arc::clone(&clock);
        let turns = PageTurns::by(move || *locked(&goes_by));
        let given = || PageGiven {
            time: Arc::new(|| None),
            texts: Arc::new(Told::default()),
            touch: false,
            acts: Arc::new(|_| true),
        };
        let page = || One {
            board: PageBoard::among(given(), &turns),
            said: BTreeMap::new(),
            beside: 0,
            is_seen: true,
            had: HashMap::new(),
        };
        Self {
            dice: Dice(seed),
            clock,
            pages: std::iter::repeat_with(page).take(PAGES as usize).collect(),
            set_off: 0,
            stood: 0,
        }
    }

    fn now(&self) -> Instant {
        *locked(&self.clock)
    }

    /// What this page says next.
    fn changes(&mut self, at: usize) {
        let dice = &mut self.dice;
        let page = &mut self.pages[at];
        if dice.throw(4) == 0 {
            page.beside = dice.one_of(&[0, 0, 1_500]);
        }
        if dice.throw(4) == 0 || page.said.is_empty() {
            let count = dice.one_of(&[5, 70, 300]);
            page.said.retain(|key, _| *key < count);
            for key in 0..count {
                page.said.entry(key).or_insert(Said {
                    scene: 0,
                    x: 0.0,
                    opacity: 1.0,
                    ms: None,
                });
            }
        }
        let (moves, pales, leaves) = (dice.throw(2), dice.throw(4), dice.throw(6));
        let scene = dice.throw(2) as usize;
        for said in page.said.values_mut() {
            said.ms = dice.one_of(&[None, Some(100), Some(1_000), Some(10_000)]);
            if moves == 0 && dice.throw(8) > 0 {
                said.x = dice.throw(400) as f32;
            }
            if pales == 0 {
                said.opacity = dice.one_of(&[1.0, 0.5, 0.2]);
            }
            if leaves == 0 {
                said.scene = scene;
            }
        }
    }

    /// The page has its turn, and another one if something of it was to come from
    /// somewhere.
    fn draws(&mut self, at: usize, told: &str) {
        let now = self.now();
        let before = self.pages[at].courses();
        self.pages[at].board.board().draws();
        let courses = self.pages[at].courses();
        let is_flying = |course: &&Course| course.is_in_air(now);
        let flying = |page: &One| page.courses().values().filter(is_flying).count();
        let in_all: usize = self.pages.iter().map(flying).sum();
        let own = courses.values().filter(is_flying).count();
        assert!(own <= air::MAX_MOVING, "{told}: {own} on their way");
        assert!(in_all <= air::MAX_MOVING_IN_ALL, "{told}: {in_all} in all");

        let seen = self.pages.iter().filter(|page| page.is_seen);
        let nodes: usize = seen.map(One::nodes).sum();
        let is_crowded = nodes > air::MAX_BESIDE;
        // The clock may stand still between two turns: what set off in the one before
        // does not do so now.
        let sets_off = |(key, course): &(&Arc<str>, &Course)| {
            let goes = |one: &Course| one.moves.map(|flight| (flight.since, one.to));
            let pales = |one: &Course| one.fades.map(|flight| (flight.since, one.seen));
            let had = before.get(*key);
            let moves = goes(course).filter(|(since, _)| *since == now);
            let fades = pales(course).filter(|(since, _)| *since == now);
            let is_new = (moves.is_some() && had.and_then(goes) != moves)
                || (fades.is_some() && had.and_then(pales) != fades);
            is_new && course.is_in_air(now)
        };
        let new = courses.iter().filter(sets_off).count();
        assert!(!is_crowded || new == 0, "{told}: {new} beside {nodes}");

        let layers = |page: &One| page.courses().values().filter(|one| one.has_layer).count();
        let in_all_layers: usize = self.pages.iter().map(layers).sum();
        let own_layers = layers(&self.pages[at]);
        assert!(own_layers <= air::MAX_FADED, "{told}: {own_layers}");
        assert!(in_all_layers <= air::MAX_FADED_IN_ALL, "{told}");
        let is_room = own_layers < air::MAX_FADED && in_all_layers < air::MAX_FADED_IN_ALL;
        let page = &self.pages[at];
        for (key, said) in &page.said {
            let key = format!("thing {key}");
            let course = &courses[&*key];
            let is_there = !course.is_in_air(now);
            let is_lost = is_there && is_room && said.opacity < 1.0 && !course.has_layer;
            assert!(!is_lost, "{told}: {key} is pale in its colours: {course:?}");
            // Where there is room, what the page moves does move.
            let had = before.get(&*key).filter(|had| had.scene == course.scene);
            let is_other = had.is_some_and(|had| had.to != course.to);
            let is_to_go = is_other && page.is_seen && said.ms.is_some();
            if is_to_go && course.moves.is_none() {
                let is_full = own >= air::MAX_MOVING || in_all >= air::MAX_MOVING_IN_ALL;
                let is_new = had.is_some() && page.had.is_empty();
                assert!(is_crowded || is_full || is_new, "{told}: {key} stands");
                self.stood += 1;
            }
        }
        self.set_off += u32::try_from(new).expect("few");
        self.pages[at].had = courses;
    }

    fn steps(&mut self, told: &str) {
        let at = self.dice.throw(PAGES) as usize;
        let by = self.dice.one_of(&[0, 20, 300, 4_000]);
        *locked(&self.clock) += Duration::from_millis(by);
        if self.dice.throw(6) == 0 {
            let page = &mut self.pages[at];
            page.is_seen = !page.is_seen;
            page.board.set_seen(page.is_seen);
            self.draws(at, &format!("{told}, page {at} seen or hidden"));
            return;
        }
        self.changes(at);
        let page = self.pages[at].page().page();
        self.pages[at].board.show(&page);
        self.draws(at, &format!("{told}, page {at}"));
    }
}

#[test]
fn whatever_the_pages_do_they_have_no_more_of_the_air_than_there_is_and_no_less() {
    let only = std::env::var("SEED")
        .ok()
        .and_then(|seed| seed.parse().ok());
    let seeds = only.map_or(1..SEEDS + 1, |seed| seed..seed + 1);
    let (mut set_off, mut stood) = (0, 0);
    for seed in seeds {
        let mut all = All::new(seed);
        for step in 0..STEPS {
            all.steps(&format!("seed {seed}, step {step}"));
        }
        set_off += all.set_off;
        stood += all.stood;
    }
    let is_enough = set_off > 0 && stood > 0;
    assert!(only.is_some() || is_enough, "nothing was looked at");
}
