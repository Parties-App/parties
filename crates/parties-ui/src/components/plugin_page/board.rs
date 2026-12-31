//! What lies between whoever opened a page and what draws it.

use std::{
    collections::{BTreeSet, HashMap, HashSet},
    sync::{Arc, Mutex, MutexGuard, PoisonError, atomic::AtomicBool},
    time::Duration,
};

use lurq::core::Signal;
use parties_plugin_api::page::{Action, Difference, Element, Node, Page, Picture};
use parties_proto::bytes::Bytes;

use super::{
    PageGiven,
    focus::Focus,
    moving::Beats,
    pictures::{Pictures, PixelSize, Pixels, Wish, decoding},
    place::{Stand, stand_of_root},
    shown::Shown,
    words::made,
};
use crate::model::Avatar;

/// What the window needs for a node that is new or somewhere else.
const PLACED: Duration = Duration::from_micros(20);
/// The same for one that is something else or looks different.
const CHANGED: Duration = Duration::from_micros(40);
/// What each of what such a node lies in adds: all of them are laid out anew.
const A_LEVEL: Duration = Duration::from_micros(6);
/// The same for a kilobyte of texts that are other ones: their lines are broken
/// anew.
const A_KIB_OF_TEXT: Duration = Duration::from_micros(110);
/// How many times as long as that it takes until the next page may come.
const REST: u32 = 3;

/// Somebody a page shows.
#[derive(Clone, Debug, PartialEq)]
pub struct PagePerson {
    pub user_id: u64,
    /// The name the party shows.
    pub name: String,
    pub avatar: Avatar,
}

/// The page that is shown, and all it is drawn with. Every copy is the same
/// board. It takes everything from any thread; what says that it makes texts
/// or reads pictures is not for the window's.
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
    given: PageGiven,
    /// Held by whoever changes the board for as long as that takes. What draws
    /// never waits for it.
    changing: Mutex<Texts>,
    shown: Mutex<Arc<Shown>>,
    pub pictures: Mutex<Pictures>,
    pub beats: Beats,
    pub focus: Focus,
    /// The key of the root, and how it stands in the place of the page.
    root: Signal<Option<(Arc<str>, Stand)>>,
    is_seen: Signal<bool>,
    /// It waits for the thread that decodes pictures.
    pub is_in_line: AtomicBool,
}

/// What makes texts of messages now.
struct Texts(Arc<dyn super::PageTexts>);

/// A node as it is to be drawn, and the page it is of.
pub(super) struct Seen {
    pub shown: Arc<Shown>,
    pub index: u32,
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

    /// How much of it is seen. See [`MAX_FADED`](super::shown::MAX_FADED).
    pub fn opacity(&self) -> f32 {
        let opacity = self.node().style.opacity;
        let is_faded = opacity <= 0.0 || self.shown.faded.contains(&self.index);
        if is_faded { opacity } else { 1.0 }
    }
}

impl PageBoard {
    /// A board with nothing on it.
    #[must_use]
    pub fn new(given: PageGiven) -> Self {
        Self(Arc::new(Board {
            changing: Mutex::new(Texts(Arc::clone(&given.texts))),
            given,
            shown: Mutex::default(),
            pictures: Mutex::default(),
            beats: Beats::default(),
            focus: Focus::default(),
            root: Signal::new(None),
            is_seen: Signal::new(true),
            is_in_line: AtomicBool::new(false),
        }))
    }

    /// Shows `page`, which differs by `difference` from the one before. It
    /// makes the texts of its messages, and lets go of the pictures it does not
    /// name.
    ///
    /// The next page is not to be shown before the time this answers with has gone
    /// by: a page that is another one each time would else take all of the window's
    /// thread. Only the newest is of use by then.
    #[must_use]
    pub fn show(&self, page: &Arc<Page>, difference: &Difference) -> Duration {
        let texts = locked(&self.0.changing);
        let before = self.0.shown();
        let mut after = before.followed_by(page, difference);
        after.words = Arc::new(made(&after, &before, &*texts.0));
        let after = Arc::new(after);
        locked(&self.0.pictures).keep(&page.names());
        *locked(&self.0.shown) = Arc::clone(&after);
        after.wakes_after(&before, difference);
        let stand = after.at(0).map(stand_of_root);
        let root = after.key_at(0).zip(stand);
        if self.0.root.with_untracked(|had| *had != root) {
            self.0.root.set(root);
        }
        self.0.focus.hand_on(&before, &after);
        rest_after(&after, difference)
    }

    /// Other texts: another language, another name of a member, another
    /// version of the plugin. It makes all of them anew.
    pub fn set_texts(&self, texts: Arc<dyn super::PageTexts>) {
        let mut changing = locked(&self.0.changing);
        *changing = Texts(texts);
        let before = self.0.shown();
        // Nothing of what was made before is as it was.
        let without = Shown {
            words: Arc::default(),
            ..Shown::clone(&before)
        };
        let words = Arc::new(made(&without, &Shown::default(), &*changing.0));
        self.0.change(|shown| shown.words = words);
        self.0.shown().wakes_after(&before, &Difference::default());
    }

    /// The people the page shows, as they are now.
    pub fn set_people(&self, people: impl IntoIterator<Item = PagePerson>) {
        let _changing = locked(&self.0.changing);
        let people = people.into_iter().map(|person| (person.user_id, person));
        let people: Arc<HashMap<_, _>> = Arc::new(people.collect());
        let before = self.0.change(|shown| shown.people = Arc::clone(&people));
        self.0.shown().wake_those(|node| match node.element {
            Element::Avatar(id) => before.people.get(&id) != people.get(&id),
            _ => false,
        });
    }

    /// Who speaks now.
    pub fn set_speaking(&self, speaking: BTreeSet<u64>) {
        let _changing = locked(&self.0.changing);
        let speaking = Arc::new(speaking);
        let before = self
            .0
            .change(|shown| shown.speaking = Arc::clone(&speaking));
        self.0.shown().wake_those(|node| match node.element {
            Element::Avatar(id) => before.speaking.contains(&id) != speaking.contains(&id),
            _ => false,
        });
    }

    /// The file of a picture came, is another one, or went (`None`). One the
    /// page does not name is not taken. It reads what the file says of its
    /// size.
    pub fn set_picture(&self, picture: &Picture, file: Option<Bytes>) {
        let _changing = locked(&self.0.changing);
        let names_it = |node: &Node| node.element.picture() == Some(picture);
        let shown = self.0.shown();
        if !shown.page.nodes().iter().any(names_it) {
            return;
        }
        locked(&self.0.pictures).set(picture, file);
        decoding::look_after(&self.0);
    }

    /// Whether anybody sees the page. While nobody does, no clock and no bar of
    /// it runs.
    pub fn set_seen(&self, is_seen: bool) {
        if self.0.is_seen.with_untracked(|was| *was != is_seen) {
            self.0.is_seen.set(is_seen);
            if is_seen {
                self.0.beats.wake_all();
            }
        }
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
        shown.spots.get(key)?.wakes.get();
        let (index, _) = shown.node(key)?;
        Some(Seen { shown, index })
    }

    /// The person pressed the node with this key.
    pub(super) fn pressed(&self, key: &str) {
        // The page may have made another thing of it since it was drawn.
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
            (self.0.given.acts)(Action::Pressed(key.to_owned()));
        }
    }

    pub(super) fn touch(&self) -> bool {
        self.0.given.touch
    }

    pub(super) fn now_ms(&self) -> Option<u64> {
        (self.0.given.time)()
    }

    pub(super) fn is_seen(&self) -> bool {
        self.0.is_seen.get()
    }

    pub(super) fn pixels(&self, picture: &Picture, size: Option<PixelSize>) -> Pixels {
        locked(&self.0.pictures).pixels(picture, size)
    }

    /// The size of the file of a picture. `None` while there is none.
    pub(super) fn size_of(&self, picture: &Picture) -> Option<PixelSize> {
        locked(&self.0.pictures).size_of(picture)
    }

    /// What has `wish.of` shows this picture at this size from now on.
    pub(super) fn wishes(&self, wish: Wish) {
        if locked(&self.0.pictures).wish(wish) {
            decoding::look_after(&self.0);
        }
    }

    /// It shows none any more.
    pub(super) fn wishes_none(&self, of: u64) {
        if locked(&self.0.pictures).wish_none(of) {
            decoding::look_after(&self.0);
        }
    }

    /// How many bytes the pictures take that were made to be drawn.
    #[must_use]
    pub fn picture_bytes(&self) -> usize {
        locked(&self.0.pictures).held_bytes()
    }
}

/// After what time the next page may come: three times what the window needs for
/// one that differs by this, as it was measured on one PC
/// (`docs/spikes/025-drawing-pages-of-plugins.md`).
fn rest_after(shown: &Shown, difference: &Difference) -> Duration {
    let places = |key: &str| shown.node(key).map(|(index, _)| index);
    let new = || (difference.new.iter()).filter_map(|new| places(&new.key));
    let changed = || (difference.changed.iter()).filter_map(|changed| places(&changed.key));
    let placed = difference.new.len() + difference.moved.len();
    let levels: usize = changed().map(|index| shown.depth_of(index)).sum();
    let written = new().chain(changed());
    let written: usize = written.map(|index| shown.text_of(index).len()).sum();
    REST * (PLACED * times(placed)
        + CHANGED * times(difference.changed.len())
        + A_LEVEL * times(levels)
        + A_KIB_OF_TEXT * times(written / 1_024))
}

fn times(count: usize) -> u32 {
    u32::try_from(count).unwrap_or(u32::MAX)
}

impl Board {
    pub fn shown(&self) -> Arc<Shown> {
        Arc::clone(&locked(&self.shown))
    }

    /// Changes what is shown, and says what it was. Only for whoever holds
    /// `changing`.
    fn change(&self, change: impl FnOnce(&mut Shown)) -> Arc<Shown> {
        let before = self.shown();
        let mut after = Shown::clone(&before);
        change(&mut after);
        *locked(&self.shown) = Arc::new(after);
        before
    }

    /// Draws anew what shows one of these, and says how long the window is to
    /// have for others after that.
    pub fn draw_anew(&self, pictures: &HashSet<Picture>) -> Duration {
        let shows_one = |node: &Node| {
            let picture = node.element.picture();
            picture.is_some_and(|picture| pictures.contains(picture))
        };
        REST * CHANGED * times(self.shown().wake_those(shows_one))
    }
}

/// Every value behind these locks is whole between two calls, after a panic
/// too.
pub(super) fn locked<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use parties_plugin_api::page::Weight;

    use super::*;
    use crate::fixtures::plugin_pages::{Thing, Told};

    /// The window can have drawn a page that is not the newest any more.
    #[test]
    fn a_press_counts_only_for_what_the_newest_page_can_have_pressed() {
        let acted: Arc<Mutex<Vec<Action>>> = Arc::default();
        let acts = Arc::clone(&acted);
        let board = PageBoard::new(PageGiven {
            time: Arc::new(|| None),
            texts: Arc::new(Told::default()),
            touch: false,
            acts: Arc::new(move |action| locked(&acts).push(action)),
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
            let page = thing.page();
            let difference = Difference::between(&board.0.shown().page, &page);
            let _ = board.show(&page, &difference);
            board.pressed("it");
            let heard = locked(&acted).drain(..).count();
            assert_eq!(heard, usize::from(is_heard));
        }
    }
}
