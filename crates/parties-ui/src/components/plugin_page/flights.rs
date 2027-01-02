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
        Arc, Mutex, Weak,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

pub(super) use self::course::Course;
use self::{
    air::{Air, Place},
    course::{Thing, Turning, things_of},
    reach::{Laid, Part, Parts, Screen},
};
use super::{
    board::locked,
    pose::Way,
    scene::{Stage, Zoom},
    shown::Shown,
};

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
    /// How the scenes are drawn, once that is known.
    scenes: HashMap<Arc<str>, Staged>,
    /// The pictures of members are to be made for other zooms.
    is_zoomed: bool,
    screen: Screen,
    sizes: Sizes,
    /// Something that was pale in its colours is not cut by an edge any more: it can be
    /// faded as a whole.
    is_whole: bool,
    /// When the page had its last turn. What was to be drawn until then was.
    drawn_at: Option<Instant>,
    /// By the nodes that are drawn by where the thing they lie in is.
    told: HashMap<Arc<str>, Told>,
}

/// A scene as it is drawn.
struct Staged {
    zoom: Zoom,
    stage: Weak<Stage>,
    /// What it was weighed in, if it was: how large it is drawn, and where the page is.
    had: Option<(f32, Screen, [f32; 4])>,
}

/// Whether the window or a scene gets another size again and again: all there is in the
/// scene has another one in every picture then.
#[derive(Default)]
struct Sizes {
    changed_at: Option<Instant>,
    /// It is over then.
    rest_at: Option<Instant>,
}

/// So long nothing may have changed.
const REST: Duration = Duration::from_millis(200);
/// What changes again within this does so in the same picture.
const PICTURE: Duration = Duration::from_millis(3);

/// How a page is drawn, for what its things take.
struct Drawn<'a> {
    staged: Option<&'a Staged>,
    screen: Screen,
    /// It is not at rest.
    is_changing: bool,
}

/// What [`Flights::weighs`] found.
pub(super) struct Weighed {
    /// To be drawn anew.
    pub pale: Vec<Arc<str>>,
    /// The page is to have a turn for what it can have again.
    pub asks: bool,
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
            scenes: HashMap::new(),
            is_zoomed: false,
            screen: Screen::UNKNOWN,
            sizes: Sizes::default(),
            is_whole: false,
            drawn_at: None,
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
            screen: all.screen,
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
    pub fn zooms(&self, scene: &Arc<str>, stage: &Arc<Stage>, zoom: Zoom) -> bool {
        let mut all = locked(&self.all);
        let stage = Arc::downgrade(stage);
        let had = all.scenes.remove(scene);
        let is_new = had.as_ref().is_none_or(|had| had.zoom != zoom);
        let staged = Staged {
            zoom,
            stage,
            had: had.and_then(|had| had.had),
        };
        all.scenes.insert(Arc::clone(scene), staged);
        all.is_zoomed |= is_new;
        is_new
    }

    pub fn zoom_of(&self, scene: &str) -> Option<Zoom> {
        locked(&self.all).scenes.get(scene).map(|one| one.zoom)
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
        let is_due = is_seen && (all.is_zoomed || all.is_whole || all.lands);
        let is_to_be_there = all.lands || all.is_still;
        let is_late = |course: &Course| {
            (is_seen && course.waits) || (is_to_be_there && course.is_in_air(now))
        };
        if is_due || all.things.values().any(is_late) {
            return Some(Duration::ZERO);
        }
        let moments = all.things.values().flat_map(Course::moments);
        let moments = moments.chain(all.sizes.rest_at);
        let moments = moments.filter(|at| is_seen && all.is_to_come(*at));
        let waiting = all.told.values().filter(|told| is_seen && told.is_waiting);
        let lands = waiting.map(|told| {
            let ends = all.things.get(&told.thing).and_then(Course::ends);
            ends.map_or(Duration::ZERO, |ends| ends.saturating_duration_since(now))
        });
        let moments = moments.map(|at| at.saturating_duration_since(now));
        lands.chain(moments).min()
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
        all.is_whole = false;
        let had = std::mem::take(&mut all.things);
        all.scenes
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
        let (scenes, screen) = (&all.scenes, all.screen);
        let is_changing = all.sizes.are_changing(turn.now);
        let staged = |thing: &Thing<'_>| scenes.get(&thing.scene);
        let bytes = |thing: &Thing<'_>, way: &Way| {
            let drawn = Drawn {
                staged: staged(thing),
                screen,
                is_changing,
            };
            self.picture_of(&thing.key, way, &drawn)
        };
        let zoom = |thing: &Thing<'_>| staged(thing).map_or(Zoom::NONE, |one| one.zoom);
        let mut turning = Turning {
            now: turn.now,
            is_at_once,
            room: &mut room,
            bytes: &bytes,
            zoom: &zoom,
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
            let mut moments = had_by(thing).into_iter().flat_map(Course::moments);
            let is_due = moments.any(|at| at <= turn.now && all.is_to_come(at));
            if is_woken || is_due {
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
        for thing in &things {
            if let Some(course) = courses.get_mut(&thing.key) {
                course.is_seen_in(zoom(thing));
            }
        }
        turn.air.takes(turn.place, courses.values());
        let is_any = courses
            .values()
            .any(|course| course.has_layer || course.is_cut);
        self.is_weighed.store(is_any, Ordering::Release);
        all.things = courses;
        all.drawn_at = Some(turn.now);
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

    /// The page is laid out on this screen. What is faded as a whole and has become too
    /// large for that, or is not as large all its way, is pale in its colours from now
    /// on, the largest first.
    pub fn weighs(&self, screen: Screen, number: u64, now: Instant, air: &Air) -> Weighed {
        let mut all = locked(&self.all);
        all.screen = screen;
        all.is_weighed_at(now);
        let is_changing = all.sizes.are_changing(now);
        let All { things, scenes, .. } = &mut *all;
        let drawn = |course: &Course| Drawn {
            staged: scenes.get(&course.scene),
            screen,
            is_changing,
        };
        let mut is_whole = false;
        for (key, course) in things.iter_mut() {
            if course.is_cut
                && !course.is_in_air(now)
                && self
                    .picture_of(key, &course.way(now), &drawn(course))
                    .is_some()
            {
                course.is_cut = false;
                is_whole = true;
            }
        }
        let mut faded: Vec<_> = things.iter_mut().collect();
        faded.retain(|(_, course)| course.has_layer);
        let mut pale = Vec::new();
        for (key, course) in &mut faded {
            match self.picture_of(key, &course.way(now), &drawn(course)) {
                Some(bytes) => course.bytes = bytes,
                None => {
                    course.loses_layer(now);
                    course.is_cut = true;
                    pale.push(Arc::clone(key));
                }
            }
        }
        faded.retain(|(_, course)| course.has_layer);
        faded.sort_by(|(key, one), (its, other)| {
            let larger = other.bytes.cmp(&one.bytes);
            larger.then_with(|| its.cmp(key))
        });
        let others: usize = air.bytes(now, |one| one != number).iter().sum();
        let mut taken = others + faded.iter().map(|(_, course)| course.bytes).sum::<usize>();
        for (key, course) in faded {
            if taken <= air::MAX_FADED_BYTES {
                break;
            }
            taken -= course.bytes;
            course.loses_layer(now);
            pale.push(Arc::clone(key));
        }
        air.weighs(number, things.values());
        all.is_whole |= is_whole;
        Weighed {
            pale,
            asks: is_whole || is_changing,
        }
    }

    /// What a picture of the thing with this key takes, if it is the same all this way.
    /// The toolkit makes another one for each size and keeps those it had for a while: so
    /// what grows or turns has none until it is there, and what is cut by an edge none at
    /// all, unless it is as small as the smallest of them. Nor has anything while its
    /// scene gets one size after another. Nothing before it was laid out: that is weighed
    /// before it is painted.
    fn picture_of(&self, thing: &str, way: &Way, drawn: &Drawn<'_>) -> Option<usize> {
        let Some(extent) = self.parts.extent_of(thing) else {
            return Some(0);
        };
        let stage = drawn.staged.and_then(|staged| staged.stage.upgrade());
        let fit = stage.as_ref().and_then(|stage| stage.fit.get_untracked());
        let laid = Laid {
            size: extent.size(),
            least: extent.least,
            scale: fit.map_or(1.0, |fit| fit.scale) * drawn.screen.density,
            screen: drawn.screen,
        };
        if laid.is_small(way) {
            return Some(laid.bytes(way.to, 0.0));
        }
        if !way.is_even() || drawn.is_changing {
            return None;
        }
        let beyond = stage.map(|stage| stage.beyond(way, extent.sides));
        let cut = laid.is_cut_by(way, beyond.unwrap_or([f32::NEG_INFINITY; 4]))?;
        Some(laid.bytes(way.to, cut))
    }
}

impl All {
    /// Hears whether any scene is drawn in another size than when it was weighed last.
    fn is_weighed_at(&mut self, now: Instant) {
        let mut is_changed = false;
        for staged in self.scenes.values_mut() {
            let Some(stage) = staged.stage.upgrade() else {
                continue;
            };
            let Some((fit, cuts)) = stage.fit.get_untracked().zip(stage.cuts()) else {
                continue;
            };
            let (x, y, width, height) = cuts.page().rect();
            let is_in = (fit.scale, self.screen, [x, y, width, height]);
            is_changed |= staged.had.replace(is_in).is_some_and(|had| had != is_in);
        }
        if is_changed {
            self.sizes.change(now);
        }
    }

    /// Whether what is to be drawn then was not yet.
    fn is_to_come(&self, at: Instant) -> bool {
        self.drawn_at.is_none_or(|drawn| at > drawn)
    }
}

impl Sizes {
    fn change(&mut self, now: Instant) {
        let since = self.changed_at.map(|at| now.saturating_duration_since(at));
        match since {
            Some(since) if since < PICTURE => {}
            Some(since) if since < REST => {
                (self.changed_at, self.rest_at) = (Some(now), Some(now + REST));
            }
            _ => self.changed_at = Some(now),
        }
    }

    fn are_changing(&self, now: Instant) -> bool {
        self.rest_at.is_some_and(|at| now < at)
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
