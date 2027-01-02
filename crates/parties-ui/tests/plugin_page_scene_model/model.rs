//! What the model of the scenes knows of a page, and where that has each thing in
//! every picture.

use std::collections::BTreeMap;

use lurq::animation::Easing;
use parties_plugin_api::page::{Curve, Motion};
use parties_ui::theme::motion::easing;

/// Where something is and how much is seen of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct At {
    pub x: f32,
    pub y: f32,
    pub degrees: f32,
    pub scale: f32,
    pub opacity: f32,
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

    fn ends(&self) -> u64 {
        let long = self.motion.map_or(0, |motion| {
            u64::from(motion.delay_ms) + u64::from(motion.ms)
        });
        self.since + long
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
pub struct Moving {
    place: Way<At>,
    opacity: Way<f32>,
}

impl Moving {
    pub fn at(&self, now: u64) -> At {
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

    /// When it is at its place for good.
    fn ends(&self) -> u64 {
        let fades = self.opacity.from != self.opacity.to;
        let faded = if fades { self.opacity.ends() } else { 0 };
        self.place.ends().max(faded)
    }

    fn lands(&mut self) {
        self.place = Way::there(self.place.to);
        self.opacity = Way::there(self.opacity.to);
    }
}

/// What something is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Is {
    Box,
    Button,
    /// A button with a hint.
    Sign,
    /// What can have a note under it.
    Field,
    /// A row others lie in, after so much of nothing.
    Hand(f32),
}

/// What a page says of a thing.
#[derive(Clone, Copy, Debug)]
pub struct Said {
    pub is: Is,
    pub at: At,
    pub above: i16,
    pub motion: Option<Motion>,
    pub entrance: Option<At>,
    /// The key of the hand it lies in, if it is not directly in the scene.
    pub hand: Option<usize>,
}

/// What a page says besides of its things.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Around {
    pub scene: (f32, f32),
    pub holder: Holder,
}

/// What the scene lies in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Holder {
    Row,
    Column,
    Stack,
}

pub type Page = BTreeMap<usize, Said>;

pub struct Model {
    pub said: Page,
    pub around: Around,
    things: BTreeMap<usize, Moving>,
    pub is_hidden: bool,
    pub is_still: bool,
    pub now: u64,
}

impl Model {
    pub fn new(around: Around) -> Self {
        Self {
            said: BTreeMap::new(),
            around,
            things: BTreeMap::new(),
            is_hidden: false,
            is_still: false,
            now: 0,
        }
    }

    /// The next page. In another kind of holder all in the scene is drawn for the first
    /// time, and in one with other coordinates no place is what it was.
    pub fn follows(&mut self, page: Page, around: Around) {
        let is_still = self.is_hidden || self.is_still;
        let is_at_once = is_still || self.around != around;
        let had = std::mem::take(&mut self.things);
        for (key, said) in page.iter().filter(|(_, said)| said.hand.is_none()) {
            let to = said.at;
            let mut thing = Moving {
                place: Way::there(to),
                opacity: Way::there(to.opacity),
            };
            let since = self.now;
            let way = |from, motion| Way {
                from,
                to,
                since,
                motion,
            };
            let fades = |from, motion| Way {
                from,
                to: to.opacity,
                since,
                motion,
            };
            if let Some(had) = had.get(key) {
                let motion = said.motion.filter(|_| !is_at_once);
                let was = had.at(self.now);
                let is_elsewhere = At { opacity: 0.0, ..to }
                    != At {
                        opacity: 0.0,
                        ..had.place.to
                    };
                if !is_at_once && !is_elsewhere {
                    thing.place = had.place;
                } else if motion.is_some() {
                    thing.place = way(was, motion);
                }
                if !is_at_once && had.opacity.to == to.opacity {
                    thing.opacity = had.opacity;
                } else if motion.is_some() {
                    thing.opacity = fades(was.opacity, motion);
                }
            } else if let Some(entrance) = said.entrance
                && let Some(motion) = said.motion.filter(|_| !is_still)
                && !self.said.contains_key(key)
            {
                thing.place = way(entrance, Some(motion));
                thing.opacity = fades(entrance.opacity, Some(motion));
            }
            self.things.insert(*key, thing);
        }
        self.said = page;
        self.around = around;
    }

    pub fn lands(&mut self) {
        for thing in self.things.values_mut() {
            thing.lands();
        }
    }

    /// Where what the thing lies in is drawn, or it itself if it is directly in the
    /// scene.
    pub fn at(&self, key: usize) -> Option<At> {
        Some(self.things.get(&self.of(key)?)?.at(self.now))
    }

    /// For how long it has been at its place. `None` while it is on its way.
    pub fn rests(&self, key: usize) -> Option<u64> {
        self.now
            .checked_sub(self.things.get(&self.of(key)?)?.ends())
    }

    fn of(&self, key: usize) -> Option<usize> {
        Some(self.said.get(&key)?.hand.unwrap_or(key))
    }

    /// What lies in the same hand before it, and how far from the left of that it
    /// begins.
    pub fn before(&self, key: usize) -> Option<(f32, usize)> {
        let hand = self.said.get(&key)?.hand?;
        let Is::Hand(nothing) = self.said.get(&hand)?.is else {
            return None;
        };
        let others = self.said.range(..key);
        Some((
            nothing,
            others.filter(|(_, said)| said.hand == Some(hand)).count(),
        ))
    }
}
