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

/// How something is pale.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Pale {
    /// As a whole: it can get more and less so.
    Whole,
    /// Each of its colours, for it is on its way to another size: it is so at once.
    Colours,
    /// The one or the other until it is there: its size is too near to another one to
    /// tell.
    Either,
}

/// What the model knows of a thing that lies in the scene.
#[derive(Clone, Copy, Debug)]
pub struct Moving {
    place: Way<At>,
    opacity: Way<f32>,
    pale: Pale,
    /// How much of it was seen where it came from. In its colours it is so until it has
    /// left that.
    before: Option<f32>,
}

/// How large a thing is and where its scene lies in the window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seat {
    pub sides: (f32, f32),
    pub window: (f32, f32),
    pub scale: f32,
    pub corner: (f32, f32),
}

/// What is drawn beside a thing at most, on each side.
const BESIDE: f32 = 8.0;
/// And for its smooth edge, where it is laid out.
const EDGE: f32 = 2.0;
/// Pictures for what is pale as a whole are so large and the multiples of it.
const STEP: f32 = 64.0;
/// A scene that got another size twice within this many milliseconds has to rest as long.
const REST: u64 = 200;
/// So much further than its place what settles goes.
const PAST: f32 = 0.06;

impl Seat {
    /// Whether a picture of it has the same size all this way, as far as that is sure. Once
    /// it is there it only stands.
    fn keeps(&self, way: &Way<At>, now: u64, is_changing: bool) -> Option<bool> {
        let to = way.to;
        let from = if now < way.ends() { way.from } else { to };
        let stands = (from.x, from.y) == (to.x, to.y) && is_even(from, to);
        let largest = from.scale.max(to.scale) * self.scale;
        let (wide, high) = (self.sides.0 + 2.0 * EDGE, self.sides.1 + 2.0 * EDGE);
        let across = wide.hypot(high) * largest + 2.0 * BESIDE;
        if (across - STEP).abs() < 1.0 {
            return None;
        }
        if across < STEP {
            return Some(true);
        }
        if is_changing || !is_even(from, to) {
            return Some(false);
        }
        let settles = way
            .motion
            .is_some_and(|motion| motion.curve == Curve::Settle);
        let past = if settles { PAST } else { 0.0 };
        let (sin, cos) = to.degrees.to_radians().sin_cos();
        let half = |one: f32, other: f32| (one.abs() + other.abs()) * to.scale * self.scale / 2.0;
        let half = (half(wide * cos, high * sin), half(wide * sin, high * cos));
        let along = |from: f32, to: f32| [from, to, to + (to - from) * past];
        let room = |ways: [f32; 3], half: f32, corner: f32, window: f32| {
            let room = ways.map(|at| {
                let at = at * self.scale + corner;
                (at - half).min(window - at - half)
            });
            room.into_iter().fold(f32::INFINITY, f32::min)
        };
        let across = room(along(from.x, to.x), half.0, self.corner.0, self.window.0);
        let down = room(along(from.y, to.y), half.1, self.corner.1, self.window.1);
        let least = across.min(down) - if stands { 0.0 } else { BESIDE };
        (least.abs() > 1.0).then_some(least > 0.0)
    }
}

fn is_even(one: At, other: At) -> bool {
    (one.degrees, one.scale) == (other.degrees, other.scale)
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
            opacity: self.seen(now),
        }
    }

    /// How much of it is seen.
    fn seen(&self, now: u64) -> f32 {
        let (from, to) = (self.opacity.from, self.opacity.to);
        let leaves = self
            .place
            .motion
            .map_or(0, |motion| self.place.since + u64::from(motion.delay_ms));
        match self.before {
            Some(before) if self.pale == Pale::Colours && now < leaves => before,
            _ => from + (to - from) * self.opacity.part(now, grows),
        }
    }

    /// Whether it is pale in its colours. `None` if nobody can tell. `stands` is whether a
    /// picture of it has one size where it is at rest.
    fn is_in_colours(&self, now: u64, stands: Option<bool>) -> Option<bool> {
        match self.pale {
            _ if now >= self.ends() => stands.map(|stands| !stands && self.opacity.to < 1.0),
            Pale::Whole => Some(false),
            Pale::Colours => Some(self.opacity.to < 1.0 || self.before.is_some()),
            Pale::Either => None,
        }
    }

    fn is_from_now_on(&mut self, keeps: Option<bool>) {
        self.pale = match keeps {
            Some(true) => Pale::Whole,
            Some(false) => Pale::Colours,
            None => Pale::Either,
        };
        if self.pale == Pale::Colours {
            self.opacity = Way::there(self.opacity.to);
        }
    }

    /// When it is at its place for good.
    fn ends(&self) -> u64 {
        let fades = self.opacity.from != self.opacity.to;
        let faded = if fades { self.opacity.ends() } else { 0 };
        self.place.ends().max(faded)
    }

    fn lands(&mut self) {
        *self = Self::there(At {
            opacity: self.opacity.to,
            ..self.place.to
        });
    }

    const fn there(to: At) -> Self {
        Self {
            place: Way::there(to),
            opacity: Way::there(to.opacity),
            pale: Pale::Whole,
            before: None,
        }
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
    /// Where the scene is, since when, and until when it has to rest.
    seat: Option<Seat>,
    changed_at: u64,
    rests_until: u64,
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
            seat: None,
            changed_at: 0,
            rests_until: 0,
        }
    }

    /// The next page. In another kind of holder all in the scene is drawn for the first
    /// time, and in one with other coordinates no place is what it was. `seat` is where
    /// each of its things is then.
    pub fn follows(&mut self, page: Page, around: Around, seat: Seat) {
        self.sits(seat);
        let is_still = self.is_hidden || self.is_still;
        let is_at_once = is_still || self.around != around;
        let had = std::mem::take(&mut self.things);
        for (key, said) in page.iter().filter(|(_, said)| said.hand.is_none()) {
            // How large something else in its place is, is not known before it is there.
            let is_same = self.said.get(key).is_some_and(|had| had.is == said.is);
            let mut thing = match had.get(key) {
                Some(had) => self.goes_on(had, said, is_at_once, seat),
                None => {
                    let can_come = !is_still && !self.said.contains_key(key);
                    self.comes(said, can_come, seat)
                }
            };
            if !is_same && had.contains_key(key) {
                thing.pale = Pale::Either;
            }
            self.things.insert(*key, thing);
        }
        self.said = page;
        self.around = around;
    }

    fn comes(&self, said: &Said, can_come: bool, seat: Seat) -> Moving {
        let mut thing = Moving::there(said.at);
        let entrance = said.entrance.filter(|_| can_come);
        if let Some((entrance, motion)) = entrance.zip(said.motion) {
            thing.place = self.way(entrance, said.at, motion);
            thing.opacity = self.way(entrance.opacity, said.at.opacity, motion);
            thing.before = Some(entrance.opacity);
            thing.is_from_now_on(self.keeps(seat, &thing.place));
        }
        thing
    }

    fn goes_on(&self, had: &Moving, said: &Said, is_at_once: bool, seat: Seat) -> Moving {
        let to = said.at;
        let mut thing = Moving::there(to);
        if is_at_once {
            return thing;
        }
        let was = had.at(self.now);
        let place = |at: At| At { opacity: 0.0, ..at };
        let stays = place(to) == place(had.place.to);
        if stays {
            (thing.place, thing.before) = (had.place, had.before);
        } else if let Some(motion) = said.motion {
            thing.place = self.way(was, to, motion);
        }
        let in_colours = self.is_in_colours(had);
        // What is pale in its colours cannot get less so from there on.
        let can_fade = in_colours == Some(false) || had.opacity.to >= 1.0;
        if had.opacity.to == to.opacity {
            thing.opacity = had.opacity;
        } else if let Some(motion) = said.motion.filter(|_| can_fade) {
            thing.opacity = self.way(was.opacity, to.opacity, motion);
        }
        let is_on_its_way = stays && self.now < had.place.ends();
        thing.is_from_now_on(match in_colours {
            Some(true) if is_on_its_way => Some(false),
            Some(_) => self.keeps(seat, &thing.place),
            None => None,
        });
        thing
    }

    /// The same where the scene is now.
    fn is_in_colours(&self, thing: &Moving) -> Option<bool> {
        let stands = self.seat.map(|seat| self.keeps(seat, &thing.place));
        thing.is_in_colours(self.now, stands.unwrap_or(Some(true)))
    }

    fn way<T>(&self, from: T, to: T, motion: Motion) -> Way<T> {
        Way {
            from,
            to,
            since: self.now,
            motion: Some(motion),
        }
    }

    /// The window has another size.
    pub fn resizes(&mut self, seat: Seat) {
        self.sits(seat);
        let (now, is_changing) = (self.now, self.now < self.rests_until);
        for thing in self.things.values_mut() {
            if thing.pale == Pale::Whole && now < thing.ends() {
                thing.is_from_now_on(seat.keeps(&thing.place, now, is_changing));
            }
        }
    }

    fn sits(&mut self, seat: Seat) {
        if self.seat.replace(seat).is_none_or(|had| had == seat) {
            return;
        }
        if self.changed_at > 0 && self.now - self.changed_at < REST {
            self.rests_until = self.now + REST;
        }
        self.changed_at = self.now;
    }

    fn keeps(&self, seat: Seat, way: &Way<At>) -> Option<bool> {
        seat.keeps(way, self.now, self.now < self.rests_until)
    }

    /// Whether the model knows how much of it is seen.
    pub fn is_sure(&self, key: usize) -> bool {
        let thing = self.of(key).and_then(|key| self.things.get(&key));
        thing.is_some_and(|thing| thing.pale != Pale::Either || self.now >= thing.ends())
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

    /// Whether it is not at its place yet, however much is seen of it.
    pub fn is_moving(&self, key: usize) -> bool {
        let thing = self.of(key).and_then(|key| self.things.get(&key));
        thing.is_some_and(|thing| self.now < thing.place.ends())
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
