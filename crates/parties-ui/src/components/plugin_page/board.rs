//! What lies between whoever opened a page and what draws it.

use std::{
    collections::{BTreeSet, HashMap},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use lurq::core::{ElementRef, Signal};
use parties_plugin_api::page::{Action, Element, Node, Page, Picture};
use parties_proto::bytes::Bytes;

use super::{
    PageGiven,
    controls::Controls,
    focus::Focus,
    heart::Hand,
    moving::Beats,
    pictures::{
        Pictures, PixelSize, Pixels, decoding,
        wishes::{Wish, Wished, Wishes},
    },
    place::{Stand, stand_of_root},
    shown::{MAX_BY_THEMSELVES, Shown, Wakes},
    turns::PageTurns,
    words::made,
};
use crate::model::Avatar;

/// Somebody a page shows.
#[derive(Clone, Debug, PartialEq)]
pub struct PagePerson {
    pub user_id: u64,
    /// The name the party shows.
    pub name: String,
    pub avatar: Avatar,
}

/// The page that is shown, and all it is drawn with. Every copy is the same
/// board. It takes everything from any thread but the window's, for it makes
/// texts and reads pictures; what is seen or not may come from there as well.
///
/// It takes whatever comes, as often as it comes, and draws the newest of it when
/// it has its turn ([`super::turns`]). What the person reads and presses until
/// then is the page that is drawn.
///
/// It has one view at a time: what is drawn, and the turn it has for that, are
/// kept once for a board. A page that is to be seen in two places has two.
#[derive(Clone)]
pub struct PageBoard(Arc<Board>);

/// Two are equal when they are one and the same.
impl PartialEq for PageBoard {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

/// What the copies of a [`PageBoard`] share.
pub(super) struct Board {
    /// Another one for each board there was.
    pub number: u64,
    given: PageGiven,
    pub turns: PageTurns,
    /// Held by whoever changes the board for as long as that takes. What draws
    /// never waits for it.
    changing: Mutex<Texts>,
    pages: Mutex<Pages>,
    pub pictures: Mutex<Pictures>,
    pub wishes: Mutex<Wishes>,
    /// For the thread that decodes alone, which holds it for as long as it looks.
    pub wished: Mutex<Wished>,
    pub beats: Beats,
    pub focus: Focus,
    pub controls: Controls,
    /// Where the page lies in the window.
    pub place: ElementRef,
    /// The key of the root, and how it stands in the place of the page.
    root: Signal<Option<(Arc<str>, Stand)>>,
    /// What shows the board, if anything does.
    hand: Mutex<Option<Hand>>,
    is_seen: AtomicBool,
    /// It waits for the thread that decodes pictures.
    pub is_in_line: AtomicBool,
}

/// What makes texts of messages now.
struct Texts(Arc<dyn super::PageTexts>);

/// The page the window draws, and the one that is to follow it.
#[derive(Default)]
struct Pages {
    drawn: Arc<Shown>,
    /// The same one, once that is drawn.
    newest: Arc<Shown>,
    /// What the window has to do to draw it. `None` when it did.
    wakes: Option<Wakes>,
}

/// A node as it is to be drawn, and the page it is of.
pub(super) struct Seen {
    pub shown: Arc<Shown>,
    pub index: u32,
    /// How often the page had it drawn anew.
    pub wakes: u32,
}

impl Seen {
    pub fn node(&self) -> &Node {
        // It was found there, and a page is never changed.
        &self.shown.page.nodes()[self.index as usize]
    }

    /// The text of its element.
    pub fn text(&self) -> &str {
        self.shown.text_of(self.index)
    }

    /// Its name, if that says something.
    pub fn name(&self) -> Option<&str> {
        let word = self.shown.words.of(self.index);
        let of_page = || self.node().name.as_ref().map(super::words::plain);
        let name = word.name.as_deref().or_else(of_page);
        name.filter(|name| !name.is_empty())
    }

    /// How much of it is seen, from 0 to 1.
    pub fn opacity(&self) -> f32 {
        self.shown.seen_at(self.index)
    }
}

impl PageBoard {
    /// A board with nothing on it. It shares the thread of the window with all
    /// others of the client.
    #[must_use]
    pub fn new(given: PageGiven) -> Self {
        Self::among(given, &PageTurns::of_the_client())
    }

    /// One that shares it with the others of these turns alone, and with it the
    /// room for the pictures of members.
    #[must_use]
    pub fn among(given: PageGiven, turns: &PageTurns) -> Self {
        static NUMBERS: AtomicU64 = AtomicU64::new(0);
        Self(Arc::new(Board {
            number: NUMBERS.fetch_add(1, Ordering::Relaxed),
            changing: Mutex::new(Texts(Arc::clone(&given.texts))),
            given,
            turns: turns.clone(),
            pages: Mutex::default(),
            pictures: Mutex::default(),
            wishes: Mutex::default(),
            wished: Mutex::default(),
            beats: Beats::default(),
            focus: Focus::default(),
            controls: Controls::default(),
            place: ElementRef::new(),
            root: Signal::new(None),
            hand: Mutex::default(),
            is_seen: AtomicBool::new(true),
            is_in_line: AtomicBool::new(false),
        }))
    }

    /// Shows `page` in the place of the one before. It makes the texts of its
    /// messages, and lets go of the pictures it does not name.
    pub fn show(&self, page: &Arc<Page>) {
        let texts = locked(&self.0.changing);
        let before = self.0.newest();
        let mut after = Shown {
            page: Arc::clone(page),
            ..Shown::clone(&before)
        };
        after.words = Arc::new(made(&after, &before, &*texts.0));
        // What draws the page asks for what is in its fields.
        let (drawn, now) = (self.0.shown(), self.0.turns.now());
        self.0.controls.takes(&after, [&before, &drawn], now);
        self.0.follows(&after);
        self.0.lets_go_of_pictures();
    }

    /// Other texts: another language, another name of a member, another
    /// version of the plugin. It makes all of them anew.
    pub fn set_texts(&self, texts: Arc<dyn super::PageTexts>) {
        let mut changing = locked(&self.0.changing);
        *changing = Texts(texts);
        let mut after = Shown::clone(&self.0.newest());
        // Nothing of what was made before is as it was.
        after.words = Arc::new(made(&after, &Shown::default(), &*changing.0));
        self.0.follows(&after);
    }

    /// The people the page shows, as they are now.
    pub fn set_people(&self, people: impl IntoIterator<Item = PagePerson>) {
        let _changing = locked(&self.0.changing);
        let people = people.into_iter().map(|person| (person.user_id, person));
        let people: HashMap<_, _> = people.collect();
        self.0.follows(&Shown {
            people: Arc::new(people),
            ..Shown::clone(&self.0.newest())
        });
    }

    /// Who speaks now.
    pub fn set_speaking(&self, speaking: BTreeSet<u64>) {
        let _changing = locked(&self.0.changing);
        self.0.follows(&Shown {
            speaking: Arc::new(speaking),
            ..Shown::clone(&self.0.newest())
        });
    }

    /// The file of a picture came, is another one, or went (`None`). One the
    /// page does not name is not taken. It reads what the file says of its
    /// size.
    pub fn set_picture(&self, picture: &Picture, file: Option<Bytes>) {
        let _changing = locked(&self.0.changing);
        let names_it = |node: &Node| node.element.picture() == Some(picture);
        if !self.0.newest().page.nodes().iter().any(names_it) {
            return;
        }
        locked(&self.0.pictures).set(picture, file);
        decoding::look_after(&self.0);
    }

    /// Whether anybody sees the page. While nobody does, nothing of it is
    /// drawn, and no clock and no bar of it runs.
    pub fn set_seen(&self, is_seen: bool) {
        self.0.is_seen.store(is_seen, Ordering::Release);
        self.0.asks_for_turn();
    }

    pub(super) fn board(&self) -> &Arc<Board> {
        &self.0
    }

    /// The root, for what draws it to hear when it is another.
    pub(super) fn root(&self) -> Option<(Arc<str>, Stand)> {
        self.0.root.get()
    }

    /// The node with this key, for what draws it to hear when it changes.
    /// `None` once the page does not have it any more.
    pub(super) fn node(&self, key: &str) -> Option<Seen> {
        let shown = self.0.shown();
        let wakes = shown.spots.get(key)?.wakes.get();
        let (index, _) = shown.node(key)?;
        Some(Seen {
            shown,
            index,
            wakes,
        })
    }

    /// The person pressed the node with this key.
    pub(super) fn pressed(&self, key: &str) {
        let can_be = self
            .0
            .shown()
            .node(key)
            .is_some_and(|(_, node)| match &node.element {
                Element::Button(button) => button.enabled,
                Element::Link(_) => true,
                _ => false,
            });
        if can_be {
            self.0.acts(Action::Pressed(key.to_owned()));
        }
    }

    pub(super) fn touch(&self) -> bool {
        self.0.given.touch
    }

    pub(super) fn now_ms(&self) -> Option<u64> {
        self.0.now_ms()
    }

    pub(super) fn pixels(&self, picture: &Picture, size: Option<PixelSize>) -> Pixels {
        locked(&self.0.pictures).pixels(picture, size)
    }

    /// The size of the file of a picture. `None` while there is none.
    pub(super) fn size_of(&self, picture: &Picture) -> Option<PixelSize> {
        locked(&self.0.pictures).size_of(picture)
    }

    /// What has the number `of` shows this picture at this size from now on.
    pub(super) fn wishes(&self, of: u64, wish: Wish) {
        if locked(&self.0.wishes).wish(of, wish) {
            decoding::look_after(&self.0);
        }
    }

    /// It shows none any more.
    pub(super) fn wishes_none(&self, of: u64) {
        if locked(&self.0.wishes).wish_none(of) {
            decoding::look_after(&self.0);
        }
    }

    /// How many bytes the pictures take that were made to be drawn.
    #[must_use]
    pub fn picture_bytes(&self) -> usize {
        locked(&self.0.pictures).held_bytes()
    }

    /// How many bytes the pictures of members take at most, on this page and on
    /// those it takes turns with.
    #[must_use]
    pub fn face_bytes(&self) -> usize {
        self.0.turns.faces().bytes_and_decoded().0
    }

    /// How often one of them was decoded.
    #[must_use]
    pub fn faces_decoded(&self) -> u64 {
        self.0.turns.faces().bytes_and_decoded().1
    }
}

impl Board {
    /// The page the window draws.
    pub fn shown(&self) -> Arc<Shown> {
        Arc::clone(&locked(&self.pages).drawn)
    }

    fn newest(&self) -> Arc<Shown> {
        Arc::clone(&locked(&self.pages).newest)
    }

    fn now_ms(&self) -> Option<u64> {
        (self.given.time)()
    }

    /// Tells what the person did. Whether that was taken.
    pub fn acts(&self, action: Action) -> bool {
        (self.given.acts)(action)
    }

    /// Has `next` drawn in the next turn, whatever was to be drawn in it before.
    /// Only for whoever holds `changing`.
    fn follows(self: &Arc<Self>, next: &Shown) {
        loop {
            let drawn = self.shown();
            let (newest, wakes) = next.in_place_of(&drawn);
            let mut pages = locked(&self.pages);
            // The window can have had its turn meanwhile.
            if Arc::ptr_eq(&pages.drawn, &drawn) {
                pages.newest = Arc::new(newest);
                pages.wakes = Some(wakes);
                break;
            }
        }
        self.asks_for_turn();
    }

    /// Something shows the board from now on. It draws the page as if there had
    /// been none before.
    pub fn begins(&self) {
        let mut pages = locked(&self.pages);
        pages.drawn = Arc::default();
        pages.wakes = Some(Wakes::default());
        drop(pages);
        self.root.set(None);
        self.focus.forget();
        self.controls.forgets_hands();
    }

    pub fn is_shown_by(&self, hand: Hand) {
        *locked(&self.hand) = Some(hand);
    }

    pub fn is_shown_no_more(self: &Arc<Self>, number: u64) {
        let mut hand = locked(&self.hand);
        if hand.take_if(|hand| hand.is_of(number)).is_some() {
            drop(hand);
            self.shows_no_faces();
            lets(self.turns.leave(self));
            lets(self.turns.end(self));
        }
    }

    /// How long it is until something is to be drawn. `None` when nothing is.
    fn wait(&self) -> Option<Duration> {
        if !self.is_seen.load(Ordering::Acquire) {
            return None;
        }
        if locked(&self.pages).wakes.is_some() {
            return Some(Duration::ZERO);
        }
        let now = self.turns.now();
        let waits = [self.beats.wait(self.now_ms(), now), self.controls.wait(now)];
        waits.into_iter().flatten().min()
    }

    /// Has a turn though the page is the one that is drawn.
    pub fn draws_once_more(self: &Arc<Self>) {
        locked(&self.pages).wakes.get_or_insert_default();
        self.asks_for_turn();
    }

    /// Stands in the line if there is something to draw, or asks again when there
    /// is.
    pub fn asks_for_turn(self: &Arc<Self>) {
        if locked(&self.hand).is_none() {
            return;
        }
        let mut wait = self.wait();
        if wait.is_some_and(|wait| wait.is_zero()) {
            wait = Some(self.turns.ask(self));
        } else {
            lets(self.turns.leave(self));
        }
        if let (Some(hand), Some(wait)) = (&*locked(&self.hand), wait) {
            hand.wakes_after(wait);
        }
    }

    /// The window begins to draw: so does the page, if it has something to draw and
    /// it is its turn.
    pub fn begins_turn(self: &Arc<Self>) {
        let is_now = self.wait().is_some_and(|wait| wait.is_zero());
        if is_now && self.turns.take(self) {
            self.draws();
        }
    }

    /// All that the window did for the turn is done.
    pub fn ends_turn(self: &Arc<Self>) {
        lets(self.turns.end(self));
        self.asks_for_turn();
    }

    fn draws(self: &Arc<Self>) {
        let mut pages = locked(&self.pages);
        let before = Arc::clone(&pages.drawn);
        let after = Arc::clone(&pages.newest);
        let wakes = pages.wakes.take();
        pages.drawn = Arc::clone(&after);
        drop(pages);
        if let Some(wakes) = wakes {
            let stand = after.at(0).map(stand_of_root);
            let root = after.key_at(0).zip(stand);
            if self.root.with_untracked(|had| *had != root) {
                self.root.set(root);
            }
            self.controls.sets(&after.page);
            for key in &wakes.together {
                after.wake(key);
            }
            self.focus.hand_on(&before, &after);
            self.focus.goes_back(&after);
            self.beats.keep(|key| after.spots.contains_key(key));
            self.shows_faces_of(&after);
            self.beats.draw_next(wakes.each);
            // The page before is not drawn any more, nor are its pictures.
            decoding::look_after(self);
        }
        let now = self.turns.now();
        self.settles(&after, now);
        for key in self.beats.turn(self.now_ms(), now) {
            after.wake(&key);
        }
    }

    /// What the person left in the controls gives way to what `drawn` says, where
    /// it is time for that. Each of them has itself drawn for it; of many, all that
    /// they lie in is, and that is one.
    fn settles(&self, drawn: &Shown, now: Instant) {
        let mut settled = self.controls.settle(drawn, now);
        if settled.len() > MAX_BY_THEMSELVES {
            drawn.add_holders(&mut settled);
            for key in &settled {
                drawn.wake(key);
            }
        }
    }

    /// The node with this key was drawn without knowing something it knows now.
    pub fn draws_again(self: &Arc<Self>, key: &Arc<str>) {
        self.beats.draw_next([Arc::clone(key)]);
        self.asks_for_turn();
    }

    /// Lets go of every picture that neither the page that is drawn names nor
    /// the newest.
    pub fn lets_go_of_pictures(&self) {
        let (drawn, newest) = (self.shown(), self.newest());
        // Before the pictures are held: the window waits for whoever holds them.
        let names = [drawn.page.names(), newest.page.names()];
        locked(&self.pictures).keep(&names);
    }

    /// Has the pictures drawn anew that changed.
    pub fn draws_changed_pictures(self: &Arc<Self>) {
        let changed = locked(&self.pictures).changes();
        if changed.is_empty() {
            return;
        }
        let shows_one = |node: &Node| {
            let picture = node.element.picture();
            picture.is_some_and(|picture| changed.contains(picture))
        };
        self.beats.draw_next(self.shown().keys_of(shows_one));
        self.asks_for_turn();
    }
}

/// Has whoever is next in the line ask.
fn lets(next: Option<Arc<Board>>) {
    if let Some(next) = next {
        next.asks_for_turn();
    }
}

/// Every value behind these locks is whole between two calls, after a panic
/// too.
pub(super) fn locked<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
impl PageBoard {
    /// One that shares the turns with no other. No turn takes any time, and so
    /// each of them is free at once.
    pub(super) fn alone(acts: impl Fn(Action) -> bool + Send + Sync + 'static) -> Self {
        let given = PageGiven {
            time: Arc::new(|| None),
            texts: Arc::new(crate::fixtures::plugin_pages::Told::default()),
            touch: false,
            acts: Arc::new(acts),
        };
        let now = Instant::now();
        Self::among(given, &PageTurns::by(move || now))
    }
}

#[cfg(test)]
mod tests {
    use parties_plugin_api::page::Weight;

    use super::*;
    use crate::fixtures::plugin_pages::Thing;

    #[test]
    fn a_press_counts_only_for_what_can_have_been_pressed() {
        let acted: Arc<Mutex<Vec<Action>>> = Arc::default();
        let acts = Arc::clone(&acted);
        let board = PageBoard::alone(move |action| {
            locked(&acts).push(action);
            true
        });
        let button = |is_enabled| {
            Thing::button("it", Weight::Normal, "Press").changed(move |element| {
                if let Element::Button(button) = element {
                    button.enabled = is_enabled;
                }
            })
        };
        for (thing, is_heard) in [
            (button(true), true),
            (button(false), false),
            (Thing::column("it"), false),
            (Thing::column("another"), false),
        ] {
            board.show(&thing.page());
            board.0.draws();
            board.pressed("it");
            let heard = locked(&acted).drain(..).count();
            assert_eq!(heard, usize::from(is_heard));
        }
    }
}
