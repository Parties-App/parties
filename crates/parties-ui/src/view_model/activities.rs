//! What runs in the voice rooms, the two menus of it, and the page that is open.
//!
//! The lines of each room have a signal of their own: a status that changes
//! draws the lines of its room anew and nothing else of the list.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use lurq::core::Signal;

use super::{ShellModel, set_if_changed, set_unless_kept};
use crate::components::plugin_page::PageBoard;
use crate::model::{
    Activities, ActivityMenu, ActivityPage, ActivityRef, PageNumber, RoomActivities, RoomId,
    VoiceRoom,
};

mod handover;

pub(crate) use handover::{PageKeyboard, PagePart};

/// The lines of a room; `None` while nothing runs there.
type Lines = Signal<Option<Arc<RoomActivities>>>;

/// How the window shows the page of an activity, for its plugin to draw it so.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageLook {
    /// The place it has, in logical pixels: its width and its height.
    pub place: (f32, f32),
    /// The user asked for less motion.
    pub still: bool,
}

pub(super) struct ActivitySignals {
    /// Of the rooms that were drawn or had something, at most one for each
    /// room of the party in front.
    lines: Mutex<HashMap<RoomId, Lines>>,
    /// The state as it was given last, for a snapshot.
    now: Mutex<Activities>,
    offered: Signal<bool>,
    menu: Signal<Option<Arc<ActivityMenu>>>,
    line_menu: Signal<Option<ActivityRef>>,
    page: Signal<Option<Arc<ActivityPage>>>,
    /// What draws the page that is open. No part of the state.
    board: Signal<Option<(PageNumber, PageBoard)>>,
    look: Signal<Option<PageLook>>,
    handover: handover::Handover,
    /// Whether each of them is open. The toolkit closes one by writing `false`.
    pub(super) menu_open: Signal<bool>,
    pub(super) line_menu_open: Signal<bool>,
    pub(super) page_menu_open: Signal<bool>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl ActivitySignals {
    pub(super) fn new(state: Activities) -> Self {
        let rooms = state.rooms.iter();
        let lines = rooms.map(|room| (room.room, Signal::new(Some(Arc::new(room.clone())))));
        Self {
            lines: Mutex::new(lines.collect()),
            offered: Signal::new(state.offered),
            menu: Signal::new(state.menu.clone().map(Arc::new)),
            line_menu: Signal::new(state.line_menu),
            page: Signal::new(state.page.clone().map(Arc::new)),
            board: Signal::new(None),
            look: Signal::new(None),
            handover: handover::Handover::default(),
            menu_open: Signal::new(state.menu.is_some()),
            line_menu_open: Signal::new(state.line_menu.is_some()),
            page_menu_open: Signal::new(state.page_menu),
            now: Mutex::new(state),
        }
    }

    fn lines_of(&self, room: RoomId) -> Lines {
        let mut lines = lock(&self.lines);
        lines
            .entry(room)
            .or_insert_with(|| Signal::new(None))
            .clone()
    }

    /// The state says this from now on. `base` is the state it was made from: a
    /// menu that is open or closed in both is the toolkit's.
    pub(super) fn follow(&self, state: Activities, base: Option<&Activities>, rooms: &[VoiceRoom]) {
        let (menu, line_menu) = (state.menu.is_some(), state.line_menu.is_some());
        let menu_kept = base.is_some_and(|base| base.menu.is_some() == menu);
        let line_kept = base.is_some_and(|base| base.line_menu.is_some() == line_menu);
        let page_menu = state.page_menu;
        let page_kept = base.is_some_and(|base| base.page_menu == page_menu);
        // Close before the state says whose menu it is, open after.
        if !menu {
            set_unless_kept(&self.menu_open, false, menu_kept);
        }
        if !line_menu {
            set_unless_kept(&self.line_menu_open, false, line_kept);
        }
        self.follow_lines(&state.rooms, rooms);
        set_if_changed(&self.offered, state.offered);
        set_if_changed(&self.menu, state.menu.clone().map(Arc::new));
        set_if_changed(&self.line_menu, state.line_menu);
        set_if_changed(&self.page, state.page.clone().map(Arc::new));
        *lock(&self.now) = state;
        set_unless_kept(&self.menu_open, menu, menu_kept);
        set_unless_kept(&self.line_menu_open, line_menu, line_kept);
        set_unless_kept(&self.page_menu_open, page_menu, page_kept);
    }

    fn follow_lines(&self, running: &[RoomActivities], rooms: &[VoiceRoom]) {
        for room in running {
            let lines = self.lines_of(room.room);
            let is_same = lines.with_untracked(|lines: &Option<Arc<RoomActivities>>| {
                lines.as_deref() == Some(room)
            });
            if !is_same {
                lines.set(Some(Arc::new(room.clone())));
            }
        }
        let busy: HashSet<RoomId> = running.iter().map(|room| room.room).collect();
        let quiet: Vec<Lines> = {
            let mut lines = lock(&self.lines);
            if lines.len() > rooms.len() {
                let there: HashSet<RoomId> = rooms.iter().map(|room| room.id).collect();
                lines.retain(|room, _| there.contains(room));
            }
            let quiet = lines.iter().filter(|(room, _)| !busy.contains(room));
            quiet.map(|(_, lines)| lines.clone()).collect()
        };
        // Apart from the lock: who follows a signal may ask for another.
        for lines in quiet {
            set_if_changed(&lines, None);
        }
    }

    /// Whether the page has the whole screen. Follows nothing.
    pub(super) fn has_page_on_screen(&self) -> bool {
        let page = self.page.get_untracked();
        page.is_some_and(|page| page.full_screen)
    }

    /// The state with the menus as the toolkit has them.
    pub(super) fn now(&self) -> Activities {
        let now = lock(&self.now).clone();
        Activities {
            menu: now.menu.filter(|_| self.menu_open.get_untracked()),
            line_menu: now
                .line_menu
                .filter(|_| self.line_menu_open.get_untracked()),
            page_menu: self.page_menu_open.get_untracked(),
            ..now
        }
    }
}

impl ShellModel {
    /// What runs in a voice room. Who asks follows that room and no other.
    pub(crate) fn activities_in(&self, room: RoomId) -> Option<Arc<RoomActivities>> {
        self.inner.signals.activities.lines_of(room).get()
    }

    /// Whether the head of the voice room has the button "Activities".
    pub(crate) fn offers_activities(&self) -> bool {
        self.inner.signals.activities.offered.get()
    }

    /// The menu of that button, while it is open.
    pub(crate) fn activity_menu(&self) -> Option<Arc<ActivityMenu>> {
        let activities = &self.inner.signals.activities;
        activities.menu.get().filter(|_| activities.menu_open.get())
    }

    /// Whether that menu is open; see [`Self::stream_menu_signal`].
    pub(crate) fn activity_menu_signal(&self) -> Signal<bool> {
        self.inner.signals.activities.menu_open.clone()
    }

    /// The activity whose line has its menu open.
    pub(crate) fn activity_line_menu(&self) -> Option<ActivityRef> {
        let activities = &self.inner.signals.activities;
        let open = activities.line_menu.get();
        open.filter(|_| activities.line_menu_open.get())
    }

    /// Whether that menu is open; see [`Self::stream_menu_signal`].
    pub(crate) fn activity_line_menu_signal(&self) -> Signal<bool> {
        self.inner.signals.activities.line_menu_open.clone()
    }

    /// The page that is open, on the canvas or put away.
    pub(crate) fn activity_page(&self) -> Option<Arc<ActivityPage>> {
        self.inner.signals.activities.page.get()
    }

    /// The same while it has the whole screen.
    pub(crate) fn page_on_screen(&self) -> Option<Arc<ActivityPage>> {
        self.activity_page().filter(|page| page.full_screen)
    }

    /// The page, for what has to act before it is drawn.
    pub(crate) fn activity_page_signal(&self) -> Signal<Option<Arc<ActivityPage>>> {
        self.inner.signals.activities.page.clone()
    }

    /// Whether the menu in its bar is open; see [`Self::stream_menu_signal`].
    pub(crate) fn page_menu_signal(&self) -> Signal<bool> {
        self.inner.signals.activities.page_menu_open.clone()
    }

    /// What draws the page with this number, once there is something.
    pub fn page_board(&self, page: PageNumber) -> Option<PageBoard> {
        let board = self.inner.signals.activities.board.get();
        board
            .filter(|(number, _)| *number == page)
            .map(|(_, board)| board)
    }

    /// Gives the page that is open what draws it, or takes it. What a plugin
    /// draws is no state: it goes to the board and not through the model. May be
    /// called from any thread.
    pub fn set_page_board(&self, board: Option<(PageNumber, PageBoard)>) {
        set_if_changed(&self.inner.signals.activities.board, board);
    }

    /// How the frame shows a page: written by the frame, and read by whoever runs
    /// the page.
    pub fn page_look_signal(&self) -> Signal<Option<PageLook>> {
        self.inner.signals.activities.look.clone()
    }
}
