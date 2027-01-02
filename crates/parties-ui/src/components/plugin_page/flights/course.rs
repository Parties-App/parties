//! How one thing in a scene gets to where the page has it.

use std::{
    mem::{Discriminant, discriminant},
    sync::Arc,
    time::Instant,
};

use parties_plugin_api::page::{Axis, Element, Motion, Node, Size};

use super::{
    super::{
        pose::{Flight, Pose},
        shown::Shown,
    },
    air::Room,
};

/// What a scene lies in, from the next on: the kinds of these. With another kind
/// anywhere among them the toolkit takes all there is in the scene for new, and puts it
/// where it is to be.
type Holders = Arc<[(Discriminant<Element>, Option<Axis>)]>;

/// Where something in a scene goes.
#[derive(Clone, Debug)]
pub(in super::super) struct Course {
    pub(super) scene: Arc<str>,
    pub(super) size: Size,
    holders: Holders,
    pub to: Pose,
    /// How much of it is seen there.
    pub seen: f32,
    /// How it gets to its place, if it does not stand there.
    pub moves: Option<Flight<Pose>>,
    /// How what is seen of it gets there.
    pub fades: Option<Flight<f32>>,
    /// It is drawn where it comes from, and sets off with the next turn.
    pub(super) waits: bool,
    /// It is faded as a whole, and what lies in it knows nothing of that.
    pub has_layer: bool,
    /// What the picture for that takes. None before it was laid out.
    pub(super) bytes: usize,
    /// Turns over whenever it sets off or is to be there at once, for the toolkit to
    /// see another place also where it is the one it was.
    pub turned: bool,
    /// What fades it was stopped: so with what is seen of it.
    is_stopped: bool,
}

/// So much less is seen of what was stopped while it was fading, for the toolkit to
/// take it for another opacity than the one it was fading to. Of what all is seen it
/// is so much more: with less it would have a picture of its own.
const STOPPED: f32 = 0.000_1;

/// Something that lies directly in a scene.
pub(super) struct Thing<'a> {
    pub key: Arc<str>,
    pub scene: Arc<str>,
    size: Size,
    holders: Holders,
    node: &'a Node,
}

pub(super) fn things_of(shown: &Shown) -> impl Iterator<Item = Thing<'_>> {
    let scenes = (0..).zip(shown.page.nodes());
    let scenes = scenes.filter_map(|(at, node)| match node.element {
        Element::Scene(size) => Some((shown.key_at(at)?, size, node)),
        _ => None,
    });
    scenes.flat_map(move |(scene, size, node)| {
        let holders = holders_of(shown, &scene);
        node.children.iter().filter_map(move |child| {
            Some(Thing {
                key: shown.key_at(*child)?,
                scene: Arc::clone(&scene),
                size,
                holders: Arc::clone(&holders),
                node: shown.at(*child)?,
            })
        })
    })
}

fn holders_of(shown: &Shown, scene: &str) -> Holders {
    let above = |key: &str| {
        let holder = shown.at(shown.spots.get(key)?.parent?)?;
        Some(&*holder.key)
    };
    let holders = std::iter::successors(above(scene), |key| above(key));
    let holders = holders.filter_map(|key| shown.node(key));
    let kinds = holders.map(|(_, node)| {
        let axis = match node.element {
            Element::Scroll(scroll) => Some(scroll.axis),
            _ => None,
        };
        (discriminant(&node.element), axis)
    });
    kinds.collect()
}

/// What a page changes the courses in.
pub(super) struct Turning<'a> {
    pub now: Instant,
    /// Nothing is to be on its way.
    pub is_at_once: bool,
    pub room: &'a mut Room,
    /// What a picture of the thing with this key takes on this way.
    pub bytes: &'a dyn Fn(&Thing<'_>, [Pose; 2]) -> usize,
}

impl Course {
    /// Of a thing that is new, and comes from somewhere if it can and the page says
    /// so.
    pub(super) fn new(thing: &Thing<'_>, can_come: bool, turning: &mut Turning<'_>) -> Self {
        let style = &thing.node.style;
        let to = Pose::of(thing.node, thing.size);
        let mut course = Self {
            scene: Arc::clone(&thing.scene),
            size: thing.size,
            holders: Arc::clone(&thing.holders),
            to,
            seen: style.opacity,
            moves: None,
            fades: None,
            waits: false,
            has_layer: false,
            bytes: 0,
            turned: false,
            is_stopped: false,
        };
        let entrance = style
            .entrance
            .filter(|_| can_come && !turning.is_at_once && style.motion.is_some());
        let entrance = entrance.filter(|_| turning.room.takes_off(false));
        let fades = entrance.is_some_and(|entrance| entrance.opacity != style.opacity);
        if entrance.is_some() {
            course.waits = true;
            course.to = Pose::before(thing.node, thing.size);
        }
        if fades || style.opacity < 1.0 {
            let bytes = (turning.bytes)(thing, [course.to, to]);
            course.takes_layer(bytes, turning.room);
        }
        if let Some(entrance) = entrance.filter(|_| course.has_layer) {
            course.seen = entrance.opacity;
        }
        course
    }

    /// The same thing as `thing` has it now, and whether it is to be drawn for that,
    /// though its node may be as it was.
    pub(super) fn followed(&self, thing: &Thing<'_>, turning: &mut Turning<'_>) -> (Self, bool) {
        let now = turning.now;
        let mut course = Self {
            size: thing.size,
            holders: Arc::clone(&thing.holders),
            to: Pose::of(thing.node, thing.size),
            seen: thing.node.style.opacity,
            waits: false,
            ..self.clone()
        };
        // Its place is told from the middle of the scene, and that is another one.
        let is_resized = self.size != thing.size;
        let is_drawn_anew = self.holders != thing.holders;
        let is_at_once = turning.is_at_once || is_resized || is_drawn_anew;
        let motion = thing.node.style.motion.filter(|_| !is_at_once);
        let was_in_air = self.is_in_air(now);
        // What goes on goes on. What sets off does so where anything may.
        let moves_on = self.is_moving(now) && !self.waits && !is_at_once && self.to == course.to;
        let fades_on = self.is_fading(now) && !is_at_once && self.seen == course.seen;
        let is_to_go = !moves_on && (self.is_moving(now) || self.to != course.to);
        let is_to_fade = !fades_on && self.seen != course.seen;
        let motion = motion.filter(|_| {
            let sets_off = is_to_go || is_to_fade;
            sets_off && turning.room.takes_off(was_in_air)
        });
        if !moves_on {
            course.sets_off(self, motion.filter(|_| is_to_go), now);
        }
        if self.has_layer {
            turning.room.gives_layer_back(self.bytes);
        }
        // What is pale in its colours cannot be faded as a whole from there on: it is
        // at once as the page has it.
        let fades = motion.filter(|_| is_to_fade && (self.has_layer || self.seen >= 1.0));
        course.has_layer = false;
        if course.seen < 1.0 || fades_on || fades.is_some() {
            let bytes = (turning.bytes)(thing, course.way(now));
            course.takes_layer(bytes, turning.room);
        }
        course.fades_from(self, fades_on, fades, now);
        if !course.is_in_air(now) && (was_in_air || motion.is_some()) {
            turning.room.lands();
        }
        let is_otherwise_pale = course.seen < 1.0 && course.has_layer != self.has_layer;
        let is_woken = self.waits || is_resized || is_otherwise_pale || (is_at_once && was_in_air);
        (course, is_woken)
    }

    /// Whether it is pale in its colours, and there is room now for a picture of it.
    pub(super) fn is_faded_after_all(
        &mut self,
        thing: &Thing<'_>,
        turning: &mut Turning<'_>,
    ) -> bool {
        if self.has_layer || self.seen >= 1.0 {
            return false;
        }
        let bytes = (turning.bytes)(thing, self.way(turning.now));
        self.takes_layer(bytes, turning.room);
        self.has_layer
    }

    /// Has it go to its place from where `had` has it now, or be there at once.
    fn sets_off(&mut self, had: &Self, motion: Option<Motion>, now: Instant) {
        self.moves = motion.map(|motion| Flight {
            from: had.pose(now),
            since: now,
            motion,
        });
        if had.is_moving(now) || self.to != had.to {
            self.turned = !had.turned;
        }
    }

    /// The same for how much of it is seen.
    fn fades_from(&mut self, had: &Self, goes_on: bool, motion: Option<Motion>, now: Instant) {
        if goes_on && self.has_layer {
            return;
        }
        self.fades = motion.filter(|_| self.has_layer).map(|motion| Flight {
            from: had.seen_now(now),
            since: now,
            motion,
        });
        self.is_stopped &= self.seen == had.seen;
        if had.is_fading(now) {
            self.stops_fading(had.opacity());
        }
    }

    /// The toolkit fades it to `opacity` no more.
    fn stops_fading(&mut self, opacity: f32) {
        self.is_stopped = false;
        self.is_stopped = self.opacity() == opacity;
    }

    /// The opacity of it as a whole.
    pub fn opacity(&self) -> f32 {
        let seen = if self.has_layer { self.seen } else { 1.0 };
        match seen {
            _ if !self.is_stopped => seen,
            0.0 | 1.0 => seen + STOPPED,
            _ => seen - STOPPED,
        }
    }

    fn takes_layer(&mut self, bytes: usize, room: &mut Room) {
        self.has_layer = room.takes_layer(bytes);
        self.bytes = if self.has_layer { bytes } else { 0 };
    }

    /// It has no picture of its own any more, and is as pale in its colours as it is
    /// to be.
    pub(super) fn loses_layer(&mut self, now: Instant) {
        let (had, was_fading) = (self.opacity(), self.is_fading(now));
        self.has_layer = false;
        self.bytes = 0;
        self.fades = None;
        if was_fading {
            self.stops_fading(had);
        }
    }

    /// It is at its place. What sets off only then is not.
    pub(super) fn lands(&mut self) {
        self.moves = None;
        self.fades = None;
    }

    /// From where to where it is on its way at `now`, or stands.
    pub(super) fn way(&self, now: Instant) -> [Pose; 2] {
        let flight = self.moves.filter(|flight| !flight.is_over(now));
        [flight.map_or(self.to, |flight| flight.from), self.to]
    }

    /// It is on its way, or about to set off.
    fn is_moving(&self, now: Instant) -> bool {
        self.waits || self.moves.is_some_and(|flight| !flight.is_over(now))
    }

    fn is_fading(&self, now: Instant) -> bool {
        self.fades.is_some_and(|flight| !flight.is_over(now))
    }

    pub(super) fn is_in_air(&self, now: Instant) -> bool {
        self.is_moving(now) || self.is_fading(now)
    }

    /// When it is at its place.
    pub(super) fn ends(&self) -> Option<Instant> {
        let ends = [
            self.moves.map(|flight| flight.ends()),
            self.fades.map(|flight| flight.ends()),
        ];
        ends.into_iter().flatten().max()
    }

    /// Where it is drawn now.
    pub fn pose(&self, now: Instant) -> Pose {
        self.moves.map_or(self.to, |flight| flight.at(self.to, now))
    }

    fn seen_now(&self, now: Instant) -> f32 {
        self.fades
            .map_or(self.seen, |flight| flight.at(self.seen, now))
    }

    /// How what moves it is to go now, if it does.
    pub fn motions(&self) -> [Option<Motion>; 2] {
        [
            self.moves.map(|flight| flight.motion),
            self.fades.map(|flight| flight.motion),
        ]
    }
}
