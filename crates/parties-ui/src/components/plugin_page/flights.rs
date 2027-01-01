//! What lies in the scenes of a page and how each of it gets to its place.
//!
//! The toolkit moves it, and begins where it is just then. What this knows is when
//! something is to move at all, and when it is to be there at once: a page that
//! was not seen, somebody who wants less motion, a thing that is new and has no
//! entrance, and one for which there is no room in the air ([`air`]).
//!
//! What comes from somewhere is drawn there first and sets off in the turn after
//! that: the toolkit puts what it draws for the first time where it is told.

pub(super) mod air;

use std::{
    collections::{BTreeSet, HashMap},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use parties_plugin_api::page::{Element, Motion, Node, Size};

use self::air::{Air, Place, Room};
use super::{
    board::locked,
    pose::{Flight, Pose},
    scene::Zoom,
    shown::Shown,
};

/// The things of the scenes of one page.
pub(super) struct Flights(Mutex<All>);

struct All {
    things: HashMap<Arc<str>, Course>,
    /// No page was drawn yet: what is on the first one does not come from anywhere.
    is_first: bool,
    /// The person wants less motion.
    is_still: bool,
    /// All that is in the air is to be at its place, and what the next page moves as
    /// well: nobody saw the page meanwhile.
    lands: bool,
    /// How large the scenes are drawn, once that is known.
    zooms: HashMap<Arc<str>, Zoom>,
    /// The pictures of members are to be made for other zooms.
    is_zoomed: bool,
    /// By the nodes that are to be drawn anew once the thing they lie in is there.
    told: HashMap<Arc<str>, Arc<str>>,
}

/// Where something in a scene goes.
#[derive(Clone, Debug)]
pub(super) struct Course {
    scene: Arc<str>,
    size: Size,
    pub to: Pose,
    /// How much of it is seen there.
    pub seen: f32,
    /// How it gets to its place, if it does not stand there.
    pub moves: Option<Flight<Pose>>,
    /// How what is seen of it gets there.
    pub fades: Option<Flight<f32>>,
    /// It is drawn where it comes from, and sets off with the next turn.
    waits: bool,
    /// It is faded as a whole, and what lies in it knows nothing of that.
    pub has_layer: bool,
    /// Turns over whenever it sets off or is to be there at once, for the toolkit to
    /// see another place also where it is the one it was.
    pub turned: bool,
    /// What fades it was stopped: so with what is seen of it.
    pub is_stopped: bool,
}

impl Default for Flights {
    fn default() -> Self {
        Self(Mutex::new(All::new()))
    }
}

/// The page and the time a turn has.
pub(super) struct Turn<'a> {
    pub shown: &'a Shown,
    /// Whether anybody sees the page.
    pub is_seen: bool,
    pub now: Instant,
    /// Of the page, among all that share the air.
    pub place: Place,
    pub air: &'a Air,
}

impl Flights {
    /// What is drawn is drawn for the first time again.
    pub fn begins(&self) {
        let mut all = locked(&self.0);
        let is_still = all.is_still;
        *all = All {
            is_still,
            ..All::new()
        };
    }

    /// All of it is to be at its place.
    pub fn land(&self) {
        locked(&self.0).lands = true;
    }

    /// Whether the person wants less motion. It answers whether that is new.
    pub fn stills(&self, is_still: bool) -> bool {
        let mut all = locked(&self.0);
        let is_new = all.is_still != is_still;
        all.is_still = is_still;
        is_new
    }

    /// The scene with this key is drawn so large. It answers whether that is new.
    pub fn zooms(&self, scene: &Arc<str>, zoom: Zoom) -> bool {
        let mut all = locked(&self.0);
        let is_new = all.zooms.insert(Arc::clone(scene), zoom) != Some(zoom);
        all.is_zoomed |= is_new;
        is_new
    }

    pub fn zoom_of(&self, scene: &str) -> Option<Zoom> {
        locked(&self.0).zooms.get(scene).copied()
    }

    /// Whether a scene is drawn in another size since this was asked.
    pub fn has_zoomed(&self) -> bool {
        std::mem::take(&mut locked(&self.0).is_zoomed)
    }

    /// How the thing with this key gets to its place.
    pub fn of(&self, key: &str) -> Option<Course> {
        locked(&self.0).things.get(key).cloned()
    }

    /// The node with this key is drawn anew once `thing` is at its place. Whether it
    /// is not there yet.
    pub fn tells_when_there(&self, thing: &Arc<str>, node: &Arc<str>, now: Instant) -> bool {
        let mut all = locked(&self.0);
        let course = all.things.get(thing);
        let is_on_its_way = course.is_some_and(|course| course.is_in_air(now));
        if is_on_its_way {
            all.told.insert(Arc::clone(node), Arc::clone(thing));
        }
        is_on_its_way
    }

    /// Whether something moves.
    pub fn is_any_on_its_way(&self, now: Instant) -> bool {
        let all = locked(&self.0);
        all.things.values().any(|course| course.is_in_air(now))
    }

    /// How long it is until something is to be drawn for what is in the air. `None`
    /// when nothing is.
    pub fn wait(&self, is_seen: bool, now: Instant) -> Option<Duration> {
        let all = locked(&self.0);
        // A page that is seen again takes one turn in which nothing moves.
        let is_due = is_seen && (all.is_zoomed || all.lands);
        let is_to_be_there = all.lands || all.is_still;
        let is_late = |course: &Course| {
            (is_seen && course.waits) || (is_to_be_there && course.is_in_air(now))
        };
        if is_due || all.things.values().any(is_late) {
            return Some(Duration::ZERO);
        }
        let lands = all.told.values().filter(|_| is_seen).map(|thing| {
            let ends = all.things.get(thing).and_then(Course::ends);
            ends.map_or(Duration::ZERO, |ends| ends.saturating_duration_since(now))
        });
        lands.min()
    }

    /// Takes the things of the page that is drawn from now on, and answers with those
    /// that are to be drawn though nothing of their nodes may have changed.
    /// `was_there` says what was on the page before.
    pub fn follow(&self, turn: &Turn<'_>, was_there: impl Fn(&str) -> bool) -> BTreeSet<Arc<str>> {
        let mut all = locked(&self.0);
        let is_at_once = all.is_still || all.lands;
        all.lands &= !turn.is_seen;
        let is_first = all.is_first;
        all.is_first &= turn.shown.page.nodes().is_empty();
        let had = std::mem::take(&mut all.things);
        all.zooms
            .retain(|key, _| turn.shown.spots.contains_key(key));
        let things: Vec<_> = things_of(turn.shown).collect();
        let stays = things.iter().filter_map(|thing| had.get(&thing.key));
        let mut room = turn.air.room(turn.place, turn.now, stays);
        let mut woken = BTreeSet::new();
        for thing in things {
            let can_come = !is_at_once && !is_first && !was_there(&thing.key);
            let had = had.get(&thing.key);
            let had = had.filter(|had| had.scene == thing.scene);
            let (course, is_woken) = match had {
                Some(had) => had.followed(&thing, is_at_once, turn.now, &mut room),
                None => (Course::new(&thing, can_come, &mut room), false),
            };
            if is_woken {
                woken.insert(Arc::clone(&thing.key));
            }
            all.things.insert(thing.key, course);
        }
        turn.air.takes(turn.place, all.things.values());
        let All { things, told, .. } = &mut *all;
        told.retain(|node, thing| {
            let course = things.get(thing);
            let is_on_its_way = course.is_some_and(|course| course.is_in_air(turn.now));
            if !is_on_its_way {
                woken.insert(Arc::clone(node));
            }
            is_on_its_way
        });
        woken
    }
}

impl All {
    fn new() -> Self {
        Self {
            things: HashMap::new(),
            is_first: true,
            is_still: false,
            lands: false,
            zooms: HashMap::new(),
            is_zoomed: false,
            told: HashMap::new(),
        }
    }
}

/// Something that lies directly in a scene.
struct Thing<'a> {
    key: Arc<str>,
    scene: Arc<str>,
    size: Size,
    node: &'a Node,
}

fn things_of(shown: &Shown) -> impl Iterator<Item = Thing<'_>> {
    let scenes = (0..).zip(shown.page.nodes());
    let scenes = scenes.filter_map(|(at, node)| match node.element {
        Element::Scene(size) => Some((shown.key_at(at)?, size, node)),
        _ => None,
    });
    scenes.flat_map(move |(scene, size, node)| {
        node.children.iter().filter_map(move |child| {
            Some(Thing {
                key: shown.key_at(*child)?,
                scene: Arc::clone(&scene),
                size,
                node: shown.at(*child)?,
            })
        })
    })
}

impl Course {
    fn new(thing: &Thing<'_>, can_come: bool, room: &mut Room) -> Self {
        let style = &thing.node.style;
        let mut course = Self {
            scene: Arc::clone(&thing.scene),
            size: thing.size,
            to: Pose::of(thing.node, thing.size),
            seen: style.opacity,
            moves: None,
            fades: None,
            waits: false,
            has_layer: style.opacity < 1.0 && room.takes_layer(),
            turned: false,
            is_stopped: false,
        };
        let entrance = style
            .entrance
            .filter(|_| can_come && style.motion.is_some());
        let Some(entrance) = entrance.filter(|_| room.takes_flight()) else {
            return course;
        };
        course.waits = true;
        course.to = Pose::before(thing.node, thing.size);
        if entrance.opacity != style.opacity {
            course.has_layer |= style.opacity >= 1.0 && room.takes_layer();
            if course.has_layer {
                course.seen = entrance.opacity;
            }
        }
        course
    }

    /// The same thing as `thing` has it now, and whether it is to be drawn for that,
    /// though its node may be as it was.
    fn followed(
        &self,
        thing: &Thing<'_>,
        is_at_once: bool,
        now: Instant,
        room: &mut Room,
    ) -> (Self, bool) {
        let mut course = Self {
            size: thing.size,
            to: Pose::of(thing.node, thing.size),
            seen: thing.node.style.opacity,
            waits: false,
            ..self.clone()
        };
        // Its place is told from the middle of the scene, and that is another one.
        let is_resized = self.size != thing.size;
        let is_at_once = is_at_once || is_resized;
        let motion = thing.node.style.motion.filter(|_| !is_at_once);
        let was_moving = self.is_moving(now);
        let was_fading = self.is_fading(now);
        course.sets_off(self, motion, is_at_once, now, room);
        course.fades_from(self, motion, is_at_once, now, room);
        let is_woken = self.waits || is_resized || (is_at_once && (was_moving || was_fading));
        (course, is_woken)
    }

    /// Has it go to its place from where `had` has it now.
    fn sets_off(
        &mut self,
        had: &Self,
        motion: Option<Motion>,
        is_at_once: bool,
        now: Instant,
        room: &mut Room,
    ) {
        let was_moving = had.is_moving(now);
        let goes_on = was_moving && !had.waits && !is_at_once && self.to == had.to;
        if goes_on {
            return;
        }
        if was_moving {
            room.gives_flight_back();
        }
        self.moves = None;
        if was_moving || self.to != had.to {
            let goes = motion.filter(|_| room.takes_flight());
            self.moves = goes.map(|motion| Flight {
                from: had.pose(now),
                since: now,
                motion,
            });
            self.turned = !had.turned;
        }
    }

    /// The same for how much of it is seen. What is pale in its colours cannot be
    /// faded as a whole from there on: it is at once as the page has it.
    fn fades_from(
        &mut self,
        had: &Self,
        motion: Option<Motion>,
        is_at_once: bool,
        now: Instant,
        room: &mut Room,
    ) {
        let was_fading = had.is_fading(now);
        let is_other = self.seen != had.seen;
        let goes_on = was_fading && !is_other && !is_at_once;
        let fades = is_other && motion.is_some() && (had.has_layer || had.seen >= 1.0);
        let is_pale = self.seen < 1.0 && (had.has_layer || is_other);
        if had.has_layer {
            room.gives_layer_back();
        }
        self.has_layer = (is_pale || goes_on || fades) && room.takes_layer();
        if goes_on {
            return;
        }
        self.fades = motion
            .filter(|_| fades && self.has_layer)
            .map(|motion| Flight {
                from: had.seen_now(now),
                since: now,
                motion,
            });
        if is_other || was_fading {
            self.is_stopped = was_fading && !is_other;
        }
    }

    /// It is on its way, or about to set off.
    fn is_moving(&self, now: Instant) -> bool {
        self.waits || self.moves.is_some_and(|flight| !flight.is_over(now))
    }

    fn is_fading(&self, now: Instant) -> bool {
        self.fades.is_some_and(|flight| !flight.is_over(now))
    }

    fn is_in_air(&self, now: Instant) -> bool {
        self.is_moving(now) || self.is_fading(now)
    }

    /// When it is at its place.
    fn ends(&self) -> Option<Instant> {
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
