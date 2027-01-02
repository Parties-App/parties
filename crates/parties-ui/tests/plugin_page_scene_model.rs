//! Scenes held to a model: pages come at random, with things that move, come, go,
//! lie elsewhere, in something that moves as well or in another scene, and turn
//! into something else, while the page is hidden and seen again, the window changes
//! its size and the person wants less motion or does not, presses what is drawn and
//! goes through it with the keyboard. In every picture each thing has to be where the
//! model has it, and so has what is said of one. The clock is that of the test, so
//! nothing here depends on how fast a machine is.

mod common;
#[path = "plugin_page_scene_model/model.rs"]
mod model;

use std::collections::BTreeMap;

use common::{
    dice::Dice,
    page::{Begins, PageHarness, pressed},
    page_controls::PHRASE,
    scene::Drawn,
};
use model::{Around, At, Holder, Is, Model, Page, Said};
use parties_plugin_api::page::{Align, Curve, Entrance, Motion, Placement, Weight};
use parties_ui::fixtures::plugin_pages::Thing;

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
/// The one that has a hint, and the one that has a note.
const SIGN: usize = 4;
const FIELD: usize = 5;
/// What comes after the things: what some of them lie in.
const HANDS: [usize; 2] = [6, 7];
const SIDES: (f32, f32) = (40.0, 20.0);
/// Wide enough for all that may lie in it, also with the sign as large on the screen
/// as what is pressed has to be.
const HAND: (f32, f32) = (290.0, 40.0);
/// How much of nothing there is at most before what lies in it.
const NOTHING: usize = 30;
/// Between a button and its hint, a field and its note, and both and the edge.
const GAP: f32 = 6.0;
/// With less than that to spare it may be on either side.
const HAIR: f32 = 0.5;

/// What was looked at, for a model that looks at nothing to fail.
#[derive(Debug, Default)]
struct Looked {
    presses: u32,
    hints: u32,
    notes: u32,
    mounts: u32,
}

fn thrown_at(dice: &mut Dice) -> At {
    At {
        x: dice.next(500) as f32 - 50.0,
        y: dice.next(400) as f32 - 50.0,
        degrees: dice.one_of(&[0.0, 0.0, 30.0, 90.0, 180.0, 360.0, -45.0, -180.0]),
        scale: dice.one_of(&[1.0, 1.0, 1.0, 0.5, 2.0, 3.0, 0.0]),
        opacity: dice.one_of(&[1.0, 1.0, 1.0, 0.5, 0.0]),
    }
}

fn thrown(dice: &mut Dice, key: usize) -> Said {
    let motion = (dice.next(5) > 0).then(|| Motion {
        ms: dice.one_of(&[0, 100, 200, 350]),
        delay_ms: dice.one_of(&[0, 0, 50, 120]),
        curve: dice.one_of(&[Curve::Linear, Curve::Smooth, Curve::Settle]),
    });
    let is_hand = HANDS.contains(&key);
    let mut said = Said {
        is: match key {
            SIGN => Is::Sign,
            FIELD => Is::Field,
            _ if is_hand => Is::Hand(dice.next(NOTHING) as f32),
            _ if dice.next(6) == 0 => Is::Button,
            _ => Is::Box,
        },
        at: thrown_at(dice),
        above: dice.next(3) as i16,
        motion,
        entrance: (dice.next(2) == 0).then(|| thrown_at(dice)),
        hand: (dice.next(3) == 0).then(|| dice.one_of(&HANDS)),
    };
    said.hand = match key {
        SIGN => said.hand.map(|_| HANDS[0]),
        FIELD => said.hand.map(|_| HANDS[1]),
        // One more would not find its place beside them.
        3 => None,
        _ if is_hand || said.is == Is::Button => None,
        _ => said.hand,
    };
    // How pale what lies in a hand is says the hand as well.
    if is_hand || said.hand.is_some() {
        said.at.opacity = 1.0;
        said.entrance = said.entrance.map(|from| At {
            opacity: 1.0,
            ..from
        });
    }
    said
}

fn thrown_page(dice: &mut Dice, before: &Page) -> Page {
    let mut page = BTreeMap::new();
    for key in 0..THINGS.len() + HANDS.len() {
        match (dice.next(10), before.get(&key)) {
            // It goes.
            (0, _) if !HANDS.contains(&key) => continue,
            // Nothing of it changes.
            (1..=5, Some(had)) => page.insert(key, *had),
            // Or no more than how far from the side of a hand the others begin.
            (6, Some(had)) if HANDS.contains(&key) => {
                let is = Is::Hand(dice.next(NOTHING) as f32);
                page.insert(key, Said { is, ..*had })
            }
            _ => page.insert(key, thrown(dice, key)),
        };
    }
    page
}

fn thrown_around(dice: &mut Dice, had: Around) -> Around {
    match dice.next(12) {
        0 => Around {
            scene: dice.one_of(&[(400.0, 300.0), (500.0, 300.0), (300.0, 400.0)]),
            ..had
        },
        1 => Around {
            holder: dice.one_of(&[Holder::Row, Holder::Column, Holder::Stack]),
            ..had
        },
        _ => had,
    }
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

fn page(said: &Page, around: Around) -> Thing {
    let made = |key: usize, said: &Said| {
        let name = format!("thing {key}");
        let thing = match said.is {
            Is::Box => Thing::row(name),
            Is::Button => Thing::button(name, Weight::Normal, ""),
            Is::Sign => Thing::sign(name, "close", "Remove"),
            Is::Field => Thing::field(name, "Name", ""),
            Is::Hand(nothing) => {
                let nothing = Thing::row(format!("{name} begins")).sized(nothing, 1.0);
                let hand = Thing::row(name).sized(HAND.0, HAND.1).holding([nothing]);
                return hand.styled(|style| style.align = Align::Center);
            }
        };
        let thing = thing.sized(SIDES.0, SIDES.1);
        thing.painted(THINGS[key])
    };
    let direct = said.iter().filter(|(_, said)| said.hand.is_none());
    let things = direct.map(|(key, one)| {
        let held = said.iter().filter(|(_, held)| held.hand == Some(*key));
        let thing = made(*key, one).holding(held.map(|(key, held)| made(*key, held)));
        thing.styled(|style| {
            style.place = Some(placement(one.at, one.above));
            style.opacity = one.at.opacity;
            style.motion = one.motion;
            style.entrance = one.entrance.map(|from| Entrance {
                place: Some(placement(from, 0)),
                opacity: from.opacity,
            });
        })
    });
    let scene = Thing::scene("scene", around.scene.0, around.scene.1);
    let holder = match around.holder {
        Holder::Row => Thing::row("root"),
        Holder::Column => Thing::column("root"),
        Holder::Stack => Thing::stack("root"),
    };
    let whole = |thing: Thing| thing.filling().reaching();
    whole(holder).holding([whole(scene).holding(things)])
}

/// A page under the eyes and the hands of somebody.
struct Play {
    told: String,
    dice: Dice,
    harness: PageHarness,
    model: Model,
    window: (u32, u32),
    /// The keyboard is on the sign, so its hint is seen.
    has_hint: bool,
    /// The field holds what nobody is told.
    has_note: bool,
    looked: Looked,
}

impl Play {
    fn new(seed: u64) -> Self {
        let mut dice = Dice::new(seed);
        let around = Around {
            scene: (400.0, 300.0),
            holder: Holder::Column,
        };
        let mut model = Model::new(around);
        let window = (400, 300);
        let first = thrown_page(&mut dice, &BTreeMap::new());
        let begins = Begins {
            size: window,
            moving: true,
            ..Begins::default()
        };
        let harness = PageHarness::with(page(&first, around), begins);
        // On the first page nothing comes from anywhere.
        model.is_hidden = true;
        model.follows(first, around);
        model.is_hidden = false;
        Self {
            told: String::new(),
            dice,
            harness,
            model,
            window,
            has_hint: false,
            has_note: false,
            looked: Looked::default(),
        }
    }

    /// How large the scene is drawn, and where the corner of it is.
    fn fit(&self) -> (f32, f32, f32) {
        let scene = self.model.around.scene;
        let window = (self.window.0 as f32, self.window.1 as f32);
        let scale = (window.0 / scene.0).min(window.1 / scene.1);
        let left = (window.0 - scene.0 * scale) / 2.0;
        (scale, left, (window.1 - scene.1 * scale) / 2.0)
    }

    /// Where the thing is on the screen, which is `wide` where it is laid out.
    fn on_screen(&self, key: usize, wide: f32) -> Option<At> {
        let (scale, left, top) = self.fit();
        let at = self.model.at(key)?;
        let (mut x, mut y) = (at.x, at.y);
        if let Some((nothing, before)) = self.model.before(key) {
            let (sin, cos) = at.degrees.to_radians().sin_cos();
            let before: f32 = (0..before).map(|_| SIDES.0).sum();
            let far = nothing + before + wide / 2.0 - HAND.0 / 2.0;
            (x, y) = (x + far * at.scale * cos, y + far * at.scale * sin);
        }
        Some(At {
            x: left + x * scale,
            y: top + y * scale,
            scale: at.scale * scale,
            ..at
        })
    }

    /// Everything that is seen has to be where the model has it.
    #[track_caller]
    fn holds(&mut self) {
        // What came while nobody saw the page is drawn once it is seen.
        if self.model.is_hidden {
            return;
        }
        let drawn = THINGS.map(|rgb| self.harness.all_in(rgb));
        for (key, drawn) in drawn.iter().enumerate() {
            let told = &self.told;
            let Some(said) = self.model.said.get(&key) else {
                assert_eq!(drawn[..], [], "{told}: {key} is gone");
                continue;
            };
            assert_eq!(drawn.len(), 1, "{told}: {key} is there once");
            let drawn = drawn[0];
            let all = [drawn.x, drawn.y, drawn.width, drawn.height, drawn.scale];
            assert!(all.iter().all(|number| number.is_finite()), "{drawn:?}");
            let wide = drawn.width / drawn.scale;
            let at = self.on_screen(key, wide).expect("the page has it");
            let told = || format!("{told}: {key} {drawn:?} is not {at:?} of {said:?}");
            // Less than a pixel: what is nudged, and the steps of the toolkit's curves.
            let off = (drawn.x - at.x).hypot(drawn.y - at.y);
            // And by half of a degree at the end of something that turns.
            let middle = said.hand.and_then(|hand| self.on_screen(hand, HAND.0));
            let far = middle.map_or(0.0, |middle| (at.x - middle.x).hypot(at.y - middle.y));
            assert!(off < 1.0 + far * 0.5_f32.to_radians(), "{}", told());
            let turned = (drawn.degrees - at.degrees).rem_euclid(360.0);
            assert!(turned.min(360.0 - turned) < 2.0, "{}", told());
            assert!((drawn.scale - at.scale).abs() < 0.05, "{}", told());
            if said.is == Is::Box {
                assert!((drawn.opacity - at.opacity).abs() < 0.03, "{}", told());
            }
        }
        self.holds_what_is_said(&drawn);
    }

    /// A hint and a note lie at what they are said of, and wait until that is there.
    fn holds_what_is_said(&mut self, drawn: &[Vec<Drawn>; 6]) {
        for (key, is_wanted) in [(SIGN, self.has_hint), (FIELD, self.has_note)] {
            let shown = if key == SIGN {
                self.harness.hint_frame()
            } else {
                self.harness.note_frame()
            };
            let told = format!("{}: what is said of {key}", self.told);
            let Some(one) = drawn[key].first() else {
                assert_eq!(shown, None, "{told}, which is gone");
                continue;
            };
            let Some(rested) = self.model.rests(key) else {
                assert_eq!(shown, None, "{told}, which is on its way");
                continue;
            };
            if one.width.max(one.height) < 0.5 {
                assert_eq!(shown, None, "{told}, which has no size");
                continue;
            }
            let Some([x, y, width, height]) = shown else {
                // The window may still be about to draw it.
                let is_seen = one.scale > 0.02 && self.model.said[&key].at.opacity > 0.0;
                let is_missing = is_wanted && is_seen && rested > 20;
                assert!(!is_missing, "{told} is not there: {one:?}");
                continue;
            };
            let (sin, cos) = one.degrees.to_radians().sin_cos();
            let wide = (one.width * cos).abs() + (one.height * sin).abs();
            let high = (one.width * sin).abs() + (one.height * cos).abs();
            let begins = if key == SIGN {
                one.x - width / 2.0
            } else {
                one.x - wide / 2.0
            };
            let most = self.window.0 as f32 - GAP - width;
            let begins = begins.min(most).max(GAP);
            assert!((x - begins).abs() < 1.5, "{told}: {x} and not {begins}");
            let (above, below) = (one.y - high / 2.0 - GAP, one.y + high / 2.0 + GAP);
            let (wanted, is_room) = if key == SIGN {
                (above - height, above - height >= GAP + HAIR)
            } else {
                (below, below + height + HAIR <= self.window.1 as f32 - GAP)
            };
            // Where that is beyond the far side it stays in the window.
            let most = self.window.1 as f32 - GAP - height;
            let wanted = wanted.min(most).max(GAP);
            // Without room it goes to the other side, or as far as the page does.
            let is_right = !is_room || (y - wanted).abs() < 1.5;
            assert!(is_right, "{told}: {y} and not {wanted}");
            *(if key == SIGN {
                &mut self.looked.hints
            } else {
                &mut self.looked.notes
            }) += 1;
        }
    }

    /// What is seen in the middle of a button is that button, for a press as well.
    fn presses(&mut self) {
        let is_pressed = |said: &Said| matches!(said.is, Is::Button | Is::Sign);
        let buttons = self.model.said.iter().filter(|(_, said)| is_pressed(said));
        let buttons: Vec<_> = buttons.map(|(key, _)| *key).collect();
        if buttons.is_empty() {
            return;
        }
        let key = self.dice.one_of(&buttons);
        let drawn = self.harness.drawn_in(THINGS[key]);
        let point = (drawn.x, drawn.y);
        let is_outside = point.0 < 1.0
            || point.1 < 1.0
            || point.0 > self.window.0 as f32 - 1.0
            || point.1 > self.window.1 as f32 - 1.0;
        if is_outside || drawn.height < 6.0 || self.model.said[&key].at.opacity < 1.0 {
            return;
        }
        let others = (0..THINGS.len()).filter(|other| *other != key);
        let others: Vec<_> = others
            .flat_map(|other| self.harness.all_in(THINGS[other]))
            .collect();
        let own = self.model.said[&key].hand;
        let hands = HANDS
            .iter()
            .filter(|hand| Some(**hand) != own)
            .filter_map(|hand| {
                let at = self.on_screen(*hand, HAND.0)?;
                Some((at.x, at.y, HAND.0.hypot(HAND.1) * at.scale))
            });
        let others = others
            .iter()
            .map(|one| (one.x, one.y, one.width.hypot(one.height)));
        let is_covered = others
            .chain(hands)
            .any(|(x, y, across)| (x - point.0).hypot(y - point.1) < across / 2.0 + 1.0);
        if is_covered {
            return;
        }
        self.harness.acted();
        self.harness.press_at(point);
        let wanted = [pressed(&format!("thing {key}"))];
        assert_eq!(self.harness.acted(), wanted, "{}", self.told);
        self.harness.tree.mouse_move(-50.0, -50.0);
        self.harness.pass();
        self.has_hint = false;
        self.looked.presses += 1;
    }

    /// Goes with the keyboard to this one. Whether it is there.
    fn goes_to(&mut self, key: usize) -> bool {
        if self.model.is_hidden || !self.model.said.contains_key(&key) {
            return false;
        }
        let wanted = format!("thing {key}");
        let was_there = self.harness.focused().as_ref() == Some(&wanted);
        for count in 0..2 * THINGS.len() {
            self.harness.key("Tab");
            if self.harness.focused().as_ref() == Some(&wanted) {
                // It is all there is for the keyboard, and did not come to it anew.
                let is_same = was_there && count == 0;
                self.has_hint = key == SIGN && (self.has_hint || !is_same);
                return true;
            }
        }
        panic!("{}: the keyboard does not get to {key}", self.told);
    }

    fn follows(&mut self, next: Page, around: Around) {
        let is_same = |key: usize, model: &Model| {
            let hand = |page: &Page| page.get(&key).map(|said| said.hand);
            hand(&next).is_some() && hand(&next) == hand(&model.said)
        };
        let stays = is_same(SIGN, &self.model);
        self.has_note &= next.contains_key(&FIELD);
        let had = self.harness.node("scene");
        self.harness.show(page(&next, around));
        // Another kind of what holds the scene may be another scene for the toolkit, and
        // then the keyboard is nowhere.
        let is_mounted = self.harness.node("scene") != had;
        self.has_hint &= stays && !is_mounted;
        self.looked.mounts += u32::from(is_mounted);
        self.model.follows(next, around);
    }

    /// Something happens.
    fn acts(&mut self, step: usize) -> &'static str {
        match self.dice.next(14) {
            0..=4 => {
                let next = thrown_page(&mut self.dice, &self.model.said);
                let around = thrown_around(&mut self.dice, self.model.around);
                self.follows(next, around);
                "another page"
            }
            5 => {
                let (same, around) = (self.model.said.clone(), self.model.around);
                let named = page(&same, around).named(&format!("step {step}"));
                self.harness.show(named);
                self.model.follows(same, around);
                "the same page"
            }
            6 => {
                self.model.is_hidden = !self.model.is_hidden;
                let had = self.harness.node("scene");
                self.harness.board.set_seen(!self.model.is_hidden);
                self.harness.pass();
                // What came meanwhile may have had it in something else.
                self.has_hint &= self.harness.node("scene") == had;
                if self.model.is_hidden {
                    self.model.lands();
                }
                "hidden or seen"
            }
            7 => {
                let sizes = [(400, 300), (800, 600), (300, 500), (1_000, 250)];
                self.window = self.dice.one_of(&sizes);
                self.harness.tree.resize(self.window.0, self.window.1);
                self.harness.pass();
                "another size"
            }
            8 if self.dice.next(2) == 0 => {
                self.model.is_still = !self.model.is_still;
                self.harness.still.set(self.model.is_still);
                self.harness.pass();
                if self.model.is_still {
                    self.model.lands();
                }
                "more or less motion"
            }
            9 | 10 => {
                self.goes_to(SIGN);
                "the keyboard goes to the sign"
            }
            11 if !self.has_note => {
                if self.goes_to(FIELD) {
                    self.harness.pastes(PHRASE);
                    self.has_note = true;
                }
                "a phrase"
            }
            _ => "time",
        }
    }

    fn goes_on(&mut self, millis: u64) {
        self.harness.advance(millis);
        self.model.now += millis;
        self.holds();
    }
}

fn plays(seed: u64) -> Looked {
    let mut play = Play::new(seed);
    play.told = format!("seed {seed}, the first page");
    play.holds();
    for step in 0..STEPS {
        play.told = format!("seed {seed}, step {step}");
        let did = play.acts(step);
        play.told = format!("seed {seed}, step {step}, {did}");
        play.holds();
        for _ in 0..play.dice.next(12) {
            play.goes_on(20);
            if !play.model.is_hidden && play.dice.next(6) == 0 {
                play.presses();
            }
        }
    }
    play.told = format!("seed {seed}, the end");
    play.model.is_hidden = false;
    play.harness.board.set_seen(true);
    play.harness.pass();
    play.goes_on(1_000);
    play.looked
}

#[test]
fn whatever_comes_things_are_where_they_should_be_in_every_picture() {
    let only = std::env::var("SEED")
        .ok()
        .and_then(|seed| seed.parse().ok());
    let seeds = only.map_or(1..SEEDS + 1, |seed| seed..seed + 1);
    let is_whole = only.is_none();
    let mut all = Looked::default();
    for looked in seeds.map(plays) {
        all.presses += looked.presses;
        all.hints += looked.hints;
        all.notes += looked.notes;
        all.mounts += looked.mounts;
    }
    let is_enough = all.presses > 100 && all.hints > 500 && all.notes > 500 && all.mounts > 10;
    assert!(!is_whole || is_enough, "too little was looked at: {all:?}");
}
