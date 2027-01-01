//! Scenes held to a model: pages come at random, with things that move, come, go,
//! lie elsewhere and turn into something else, while the page is hidden and seen
//! again, the window changes its size and the person wants less motion or does not.
//! In every picture each thing has to be where the model has it. The clock is that
//! of the test, so nothing here depends on how fast a machine is.

mod common;

use std::collections::BTreeMap;

use common::{
    dice::Dice,
    page::{Begins, PageHarness},
    scene::Drawn,
};
use lurq::animation::Easing;
use parties_plugin_api::page::{Curve, Entrance, Motion, Placement, Weight};
use parties_ui::{fixtures::plugin_pages::Thing, theme::motion::easing};

const SEEDS: u64 = 24;
const STEPS: usize = 60;
/// The colours the things are found by.
const THINGS: [[u8; 3]; 6] = [
    [200, 10, 10],
    [10, 200, 10],
    [10, 10, 200],
    [200, 200, 10],
    [200, 10, 200],
    [10, 200, 200],
];
const SCENE: (f32, f32) = (400.0, 300.0);
const SIDES: (f32, f32) = (40.0, 20.0);

/// Where something is and how much is seen of it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct At {
    x: f32,
    y: f32,
    degrees: f32,
    scale: f32,
    opacity: f32,
}

#[derive(Clone, Copy, Debug)]
struct Way<T> {
    from: T,
    to: T,
    since: u64,
    motion: Option<Motion>,
}

impl<T: Copy> Way<T> {
    const fn there(to: T) -> Self {
        Self {
            from: to,
            to,
            since: 0,
            motion: None,
        }
    }

    /// How much of the way is behind it, as the curve has it.
    fn part(&self, now: u64, ease: fn(Curve) -> Easing) -> f32 {
        let Some(motion) = self.motion else {
            return 1.0;
        };
        let begins = self.since + u64::from(motion.delay_ms);
        let gone = now.saturating_sub(begins) as f64;
        let part = match motion.ms {
            0 if now >= begins => 1.0,
            0 => 0.0,
            ms => (gone / f64::from(ms)).min(1.0),
        };
        ease(motion.curve).evaluate(part) as f32
    }
}

fn goes(curve: Curve) -> Easing {
    match curve {
        Curve::Linear => Easing::Linear,
        Curve::Smooth => easing::STANDARD,
        Curve::Settle => easing::SETTLE,
    }
}

/// As its size and how much of it is seen do: never too far.
fn grows(curve: Curve) -> Easing {
    match curve {
        Curve::Settle => easing::SPRING,
        other => goes(other),
    }
}

/// What the model knows of a thing that lies in the scene.
#[derive(Clone, Copy, Debug)]
struct Moving {
    place: Way<At>,
    opacity: Way<f32>,
}

impl Moving {
    fn at(&self, now: u64) -> At {
        let (outer, inner) = (self.place.part(now, goes), self.place.part(now, grows));
        let between = |from: f32, to: f32, part: f32| from + (to - from) * part;
        let (from, to) = (self.place.from, self.place.to);
        At {
            x: between(from.x, to.x, outer),
            y: between(from.y, to.y, outer),
            degrees: between(from.degrees, to.degrees, (outer + inner) / 2.0),
            scale: between(from.scale, to.scale, inner),
            opacity: between(
                self.opacity.from,
                self.opacity.to,
                self.opacity.part(now, grows),
            ),
        }
    }

    fn lands(&mut self) {
        self.place = Way::there(self.place.to);
        self.opacity = Way::there(self.opacity.to);
    }
}

/// What a page says of a thing.
#[derive(Clone, Copy, Debug)]
struct Said {
    at: At,
    above: i16,
    motion: Option<Motion>,
    entrance: Option<At>,
    /// It lies in something else of the scene, and not directly in it.
    is_held: bool,
    /// It is a button and not a box.
    is_button: bool,
}

#[derive(Default)]
struct Model {
    said: BTreeMap<usize, Said>,
    things: BTreeMap<usize, Moving>,
    is_hidden: bool,
    is_still: bool,
    now: u64,
}

impl Model {
    fn follows(&mut self, page: BTreeMap<usize, Said>) {
        let is_at_once = self.is_hidden || self.is_still;
        let had = std::mem::take(&mut self.things);
        for (key, said) in page.iter().filter(|(_, said)| !said.is_held) {
            let (to, motion) = (said.at, said.motion.filter(|_| !is_at_once));
            let mut thing = Moving {
                place: Way::there(to),
                opacity: Way::there(to.opacity),
            };
            let way = |from, to| Way {
                from,
                to,
                since: self.now,
                motion,
            };
            let fades = |from| Way {
                from,
                to: to.opacity,
                since: self.now,
                motion,
            };
            if let Some(had) = had.get(key) {
                let was = had.at(self.now);
                let is_elsewhere = At { opacity: 0.0, ..to }
                    != At {
                        opacity: 0.0,
                        ..had.place.to
                    };
                if !is_at_once && !is_elsewhere {
                    thing.place = had.place;
                } else if motion.is_some() {
                    thing.place = way(was, to);
                }
                if !is_at_once && had.opacity.to == to.opacity {
                    thing.opacity = had.opacity;
                } else if motion.is_some() {
                    thing.opacity = fades(was.opacity);
                }
            } else if let Some(entrance) = said.entrance
                && motion.is_some()
                && !self.said.contains_key(key)
            {
                thing.place = way(entrance, to);
                thing.opacity = fades(entrance.opacity);
            }
            self.things.insert(*key, thing);
        }
        self.said = page;
    }

    fn lands(&mut self) {
        for thing in self.things.values_mut() {
            thing.lands();
        }
    }
}

fn thrown_at(dice: &mut Dice) -> At {
    At {
        x: dice.next(500) as f32 - 50.0,
        y: dice.next(400) as f32 - 50.0,
        degrees: dice.one_of(&[0.0, 0.0, 30.0, 90.0, 180.0, 360.0, -45.0, -180.0]),
        scale: dice.one_of(&[1.0, 1.0, 0.5, 2.0, 3.0]),
        opacity: dice.one_of(&[1.0, 1.0, 1.0, 0.5, 0.0]),
    }
}

fn thrown_page(dice: &mut Dice, before: &BTreeMap<usize, Said>) -> BTreeMap<usize, Said> {
    let mut page = BTreeMap::new();
    for key in 0..THINGS.len() {
        let had = before.get(&key);
        match dice.next(10) {
            // It goes.
            0 => continue,
            // Nothing of it changes.
            1..=4 if had.is_some() => {
                page.insert(key, *had.expect("it was there"));
                continue;
            }
            _ => {}
        }
        let motion = (dice.next(5) > 0).then(|| Motion {
            ms: dice.one_of(&[0, 100, 200, 350]),
            delay_ms: dice.one_of(&[0, 0, 50, 120]),
            curve: dice.one_of(&[Curve::Linear, Curve::Smooth, Curve::Settle]),
        });
        let said = Said {
            at: thrown_at(dice),
            above: dice.next(3) as i16,
            motion,
            entrance: (dice.next(2) == 0).then(|| thrown_at(dice)),
            is_held: dice.next(8) == 0,
            is_button: dice.next(6) == 0,
        };
        page.insert(key, said);
    }
    page
}

fn placement(at: At, above: i16) -> Placement {
    Placement {
        x: at.x,
        y: at.y,
        degrees: at.degrees,
        scale: at.scale,
        above,
    }
}

fn page(said: &BTreeMap<usize, Said>) -> Thing {
    let thing = |(key, said): (&usize, &Said)| {
        let name = format!("thing {key}");
        let thing = if said.is_button {
            Thing::button(name, Weight::Normal, "")
        } else {
            Thing::row(name)
        };
        let thing = thing.sized(SIDES.0, SIDES.1).painted(THINGS[*key]);
        if said.is_held {
            return Thing::stack(format!("holder {key}"))
                .at(200.0, 150.0)
                .holding([thing]);
        }
        let entrance = said.entrance.map(|from| Entrance {
            place: Some(placement(from, 0)),
            opacity: from.opacity,
        });
        thing.styled(|style| {
            style.place = Some(placement(said.at, said.above));
            style.opacity = said.at.opacity;
            style.motion = said.motion;
            style.entrance = entrance;
        })
    };
    let scene = Thing::scene("scene", SCENE.0, SCENE.1);
    scene.filling().reaching().holding(said.iter().map(thing))
}

/// Everything that is seen has to be where the model has it.
#[track_caller]
fn holds(harness: &mut PageHarness, model: &Model, window: (f32, f32), step: &str) {
    let scale = (window.0 / SCENE.0).min(window.1 / SCENE.1);
    let (left, top) = (
        (window.0 - SCENE.0 * scale) / 2.0,
        (window.1 - SCENE.1 * scale) / 2.0,
    );
    for (key, rgb) in THINGS.iter().enumerate() {
        let drawn = harness.all_in(*rgb);
        let Some(said) = model.said.get(&key) else {
            assert_eq!(drawn, [], "{step}: {key} is gone");
            continue;
        };
        assert_eq!(drawn.len(), 1, "{step}: {key} is there once");
        let drawn = drawn[0];
        let Some(thing) = model.things.get(&key) else {
            drawn.is_at(window.0 / 2.0, window.1 / 2.0);
            continue;
        };
        let at = thing.at(model.now);
        let (x, y) = (left + at.x * scale, top + at.y * scale);
        let told = || format!("{step}: {key} {drawn:?} is not {at:?} of {thing:?}");
        // Less than a pixel: what is nudged, and the steps of the toolkit's curves.
        let off = (drawn.x - x).hypot(drawn.y - y);
        assert!(off < 1.0, "{}", told());
        let turned = (drawn.degrees - at.degrees).rem_euclid(360.0);
        assert!(turned.min(360.0 - turned) < 2.0, "{}", told());
        assert!((drawn.scale - at.scale * scale).abs() < 0.05, "{}", told());
        if !said.is_button {
            assert!((drawn.opacity - at.opacity).abs() < 0.03, "{}", told());
        }
        check_is_number(&drawn);
    }
}

fn check_is_number(drawn: &Drawn) {
    let all = [drawn.x, drawn.y, drawn.width, drawn.height, drawn.scale];
    assert!(all.iter().all(|number| number.is_finite()), "{drawn:?}");
}

fn plays(seed: u64) {
    let mut dice = Dice::new(seed);
    let mut model = Model::default();
    let mut window = (400, 300);
    // On the first page nothing comes from anywhere.
    let first = thrown_page(&mut dice, &BTreeMap::new());
    let begins = Begins {
        size: window,
        moving: true,
        ..Begins::default()
    };
    let mut harness = PageHarness::with(page(&first), begins);
    model.is_hidden = true;
    model.follows(first);
    model.is_hidden = false;
    for step in 0..STEPS {
        let did = match dice.next(12) {
            0..=4 => {
                let next = thrown_page(&mut dice, &model.said);
                harness.show(page(&next));
                model.follows(next);
                "another page"
            }
            5 => {
                let same = model.said.clone();
                harness.show(page(&same).named(&format!("step {step}")));
                model.follows(same);
                "the same page"
            }
            6 => {
                model.is_hidden = !model.is_hidden;
                harness.board.set_seen(!model.is_hidden);
                harness.pass();
                if model.is_hidden {
                    model.lands();
                }
                "hidden or seen"
            }
            7 => {
                window = dice.one_of(&[(400, 300), (800, 600), (300, 500), (1_000, 250)]);
                harness.tree.resize(window.0, window.1);
                harness.pass();
                "another size"
            }
            8 if dice.next(2) == 0 => {
                model.is_still = !model.is_still;
                harness.still.set(model.is_still);
                harness.pass();
                if model.is_still {
                    model.lands();
                }
                "more or less motion"
            }
            _ => "time",
        };
        let told = format!("seed {seed}, step {step}, {did}");
        let window = (window.0 as f32, window.1 as f32);
        // What came while nobody saw the page is drawn once it is seen.
        if model.is_hidden {
            continue;
        }
        holds(&mut harness, &model, window, &told);
        for _ in 0..dice.next(12) {
            harness.advance(20);
            model.now += 20;
            holds(&mut harness, &model, window, &told);
        }
    }
    harness.board.set_seen(true);
    harness.advance(1_000);
    model.now += 1_000;
    let window = (window.0 as f32, window.1 as f32);
    holds(
        &mut harness,
        &model,
        window,
        &format!("seed {seed}, the end"),
    );
}

#[test]
fn whatever_comes_things_are_where_they_should_be_in_every_picture() {
    let only = std::env::var("SEED")
        .ok()
        .and_then(|seed| seed.parse().ok());
    let seeds = only.map_or(1..SEEDS + 1, |seed| seed..seed + 1);
    for seed in seeds {
        plays(seed);
    }
}
