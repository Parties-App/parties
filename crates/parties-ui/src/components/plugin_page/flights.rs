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
mod course;
#[cfg(test)]
mod pages_tests;
pub(super) mod reach;

use std::{
    collections::{BTreeSet, HashMap},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

pub(super) use self::course::Course;
use self::{
    air::{Air, Place},
    course::{Thing, Turning, things_of},
    reach::{Part, Parts},
};
use super::{board::locked, pose::Pose, scene::Zoom, shown::Shown};

/// The things of the scenes of one page.
#[derive(Default)]
pub(super) struct Flights {
    all: Mutex<All>,
    parts: Parts,
    /// Something is faded as a whole: it counts how large that is laid out.
    is_weighed: AtomicBool,
}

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
    /// How many pixels of the screen one of the window has.
    density: f32,
    /// By the nodes that are drawn by where the thing they lie in is.
    told: HashMap<Arc<str>, Told>,
}

/// Of which thing a node is to hear.
struct Told {
    thing: Arc<str>,
    /// It is, once that is there. If not it stands beside the thing, and is when that
    /// goes somewhere.
    is_waiting: bool,
}

impl Default for All {
    fn default() -> Self {
        Self {
            things: HashMap::new(),
            is_first: true,
            is_still: false,
            lands: false,
            zooms: HashMap::new(),
            is_zoomed: false,
            density: 1.0,
            told: HashMap::new(),
        }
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
        let mut all = locked(&self.all);
        let is_still = all.is_still;
        *all = All {
            is_still,
            density: all.density,
            ..All::default()
        };
    }

    /// All of it is to be at its place.
    pub fn land(&self) {
        locked(&self.all).lands = true;
    }

    /// Whether the person wants less motion. It answers whether that is new.
    pub fn stills(&self, is_still: bool) -> bool {
        let mut all = locked(&self.all);
        let is_new = all.is_still != is_still;
        all.is_still = is_still;
        is_new
    }

    /// The scene with this key is drawn so large. It answers whether that is new.
    pub fn zooms(&self, scene: &Arc<str>, zoom: Zoom) -> bool {
        let mut all = locked(&self.all);
        let is_new = all.zooms.insert(Arc::clone(scene), zoom) != Some(zoom);
        all.is_zoomed |= is_new;
        is_new
    }

    pub fn zoom_of(&self, scene: &str) -> Option<Zoom> {
        locked(&self.all).zooms.get(scene).copied()
    }

    /// Whether a scene is drawn in another size since this was asked.
    pub fn has_zoomed(&self) -> bool {
        std::mem::take(&mut locked(&self.all).is_zoomed)
    }

    /// How the thing with this key gets to its place.
    pub fn of(&self, key: &str) -> Option<Course> {
        locked(&self.all).things.get(key).cloned()
    }

    /// The node with this key is drawn by where `thing` is: it is drawn anew once that
    /// is at its place, and when it has another one. Whether it is not there yet.
    pub fn tells_when_there(&self, thing: &Arc<str>, node: &Arc<str>, now: Instant) -> bool {
        let mut all = locked(&self.all);
        let course = all.things.get(thing);
        let is_waiting = course.is_some_and(|course| course.is_in_air(now));
        let thing = Arc::clone(thing);
        all.told
            .insert(Arc::clone(node), Told { thing, is_waiting });
        is_waiting
    }

    /// Whether something moves.
    pub fn is_any_on_its_way(&self, now: Instant) -> bool {
        let all = locked(&self.all);
        all.things.values().any(|course| course.is_in_air(now))
    }

    /// How long it is until something is to be drawn for what is in the air. `None`
    /// when nothing is.
    pub fn wait(&self, is_seen: bool, now: Instant) -> Option<Duration> {
        let all = locked(&self.all);
        // A page that is seen again takes one turn in which nothing moves.
        let is_due = is_seen && (all.is_zoomed || all.lands);
        let is_to_be_there = all.lands || all.is_still;
        let is_late = |course: &Course| {
            (is_seen && course.waits) || (is_to_be_there && course.is_in_air(now))
        };
        if is_due || all.things.values().any(is_late) {
            return Some(Duration::ZERO);
        }
        let waiting = all.told.values().filter(|told| is_seen && told.is_waiting);
        let lands = waiting.map(|told| {
            let ends = all.things.get(&told.thing).and_then(Course::ends);
            ends.map_or(Duration::ZERO, |ends| ends.saturating_duration_since(now))
        });
        lands.min()
    }

    /// Takes the things of the page that is drawn from now on, and answers with those
    /// that are to be drawn though nothing of their nodes may have changed.
    /// `was_there` says what was on the page before.
    pub fn follow(&self, turn: &Turn<'_>, was_there: impl Fn(&str) -> bool) -> BTreeSet<Arc<str>> {
        let mut all = locked(&self.all);
        let is_at_once = all.is_still || all.lands;
        all.lands &= !turn.is_seen;
        let is_first = all.is_first;
        all.is_first &= turn.shown.page.nodes().is_empty();
        let had = std::mem::take(&mut all.things);
        all.zooms
            .retain(|key, _| turn.shown.spots.contains_key(key));
        self.parts.keeps(|key| turn.shown.spots.contains_key(key));
        let had_by = |thing: &Thing<'_>| {
            let had = had.get(&thing.key);
            had.filter(|had| had.scene == thing.scene)
        };
        let mut things: Vec<_> = things_of(turn.shown).collect();
        // First what is in the air and may land: there is room for the others then.
        things.sort_by_key(|thing| !had_by(thing).is_some_and(|had| had.is_in_air(turn.now)));
        let mut room = turn
            .air
            .room(turn.place, turn.now, things.iter().filter_map(had_by));
        let All { zooms, density, .. } = &*all;
        let bytes = |thing: &Thing<'_>, way| {
            let scale = zooms.get(&thing.scene).map_or(1.0, |zoom| zoom.most);
            self.bytes_of(&thing.key, way, (scale * density, *density))
        };
        let mut turning = Turning {
            now: turn.now,
            is_at_once,
            room: &mut room,
            bytes: &bytes,
        };
        let mut woken = BTreeSet::new();
        let mut courses = HashMap::with_capacity(things.len());
        for thing in &things {
            let (course, is_woken) = match had_by(thing) {
                Some(had) => had.followed(thing, &mut turning),
                None => {
                    let can_come = !is_first && !was_there(&thing.key);
                    (Course::new(thing, can_come, &mut turning), false)
                }
            };
            if is_woken {
                woken.insert(Arc::clone(&thing.key));
            }
            courses.insert(Arc::clone(&thing.key), course);
        }
        // What others gave back after these had asked.
        for thing in &things {
            let course = courses.get_mut(&thing.key);
            if course.is_some_and(|course| course.is_faded_after_all(thing, &mut turning)) {
                woken.insert(Arc::clone(&thing.key));
            }
        }
        turn.air.takes(turn.place, courses.values());
        let has_layers = courses.values().any(|course| course.has_layer);
        self.is_weighed.store(has_layers, Ordering::Release);
        all.things = courses;
        let All { things, told, .. } = &mut *all;
        told.retain(|node, told| {
            let stays = told.stays(things.get(&told.thing), had.get(&told.thing), turn.now);
            if !stays {
                woken.insert(Arc::clone(node));
            }
            stays
        });
        woken
    }

    /// The scene with this key is in the window for the first time, whatever the page
    /// had before: what is in it is at once where it goes. What comes from somewhere
    /// has not set off yet.
    pub fn mounts(&self, scene: &str) {
        let mut all = locked(&self.all);
        let things = all.things.values_mut();
        for course in things.filter(|course| *course.scene == *scene) {
            course.lands();
        }
    }

    /// The thing with this key has this node, for as long as that keeps the part.
    pub fn has_part(&self, thing: &Arc<str>, part: &Arc<Part>) {
        self.parts.adds(thing, part);
    }

    /// Whether anybody is to hear how large something is laid out.
    pub fn is_weighed(&self) -> bool {
        self.is_weighed.load(Ordering::Acquire)
    }

    /// The page is laid out, with so many pixels of the screen for one of the window.
    /// What is faded as a whole and has become too large for that is pale in its
    /// colours from now on, the largest first: it answers with these.
    pub fn weighs(&self, density: f32, number: u64, now: Instant, air: &Air) -> Vec<Arc<str>> {
        let mut all = locked(&self.all);
        all.density = density;
        let All { things, zooms, .. } = &mut *all;
        let mut faded: Vec<_> = things.iter_mut().collect();
        faded.retain(|(_, course)| course.has_layer);
        for (key, course) in &mut faded {
            let scale = zooms.get(&course.scene).map_or(1.0, |zoom| zoom.most);
            course.bytes = self.bytes_of(key, course.way(now), (scale * density, density));
        }
        faded.sort_by(|(key, one), (its, other)| {
            let larger = other.bytes.cmp(&one.bytes);
            larger.then_with(|| its.cmp(key))
        });
        let mut taken = air.bytes(now, |one| one != number);
        taken += faded.iter().map(|(_, course)| course.bytes).sum::<usize>();
        let mut pale = Vec::new();
        for (key, course) in faded {
            if taken <= air::MAX_FADED_BYTES {
                break;
            }
            taken -= course.bytes;
            course.loses_layer(now);
            pale.push(Arc::clone(key));
        }
        air.weighs(number, things.values());
        pale
    }

    /// What a picture of the thing with this key takes. Nothing before it was laid out:
    /// that is weighed before it is painted.
    fn bytes_of(&self, thing: &str, way: [Pose; 2], scale: (f32, f32)) -> usize {
        let size = self.parts.size_of(thing);
        size.map_or(0, |size| reach::bytes(size, way, scale))
    }
}

impl Told {
    /// Whether the node is as it was for the thing that is at `now` and was at `had`
    /// before.
    fn stays(&self, now: Option<&Course>, had: Option<&Course>, at: Instant) -> bool {
        let is_in_air = now.is_some_and(|course| course.is_in_air(at));
        if self.is_waiting {
            return is_in_air;
        }
        let place = |course: Option<&Course>| course.map(|one| (one.size, one.to));
        !is_in_air && place(now) == place(had)
    }
}
