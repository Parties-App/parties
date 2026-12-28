//! The windows the watched streams have for themselves: which of them have one,
//! and where each is on the screen.
//!
//! A window belongs to one stream from the moment it is asked for until it
//! closes, and a stream has one at most. The main window asks for it
//! ([`ShellModel::open_own_windows`]), and the window says when it closes
//! ([`ShellModel::own_window_closes`]). So a stream that is brought back and put
//! out again before its window heard of it keeps that one, and one whose window
//! closes already gets another.

use std::{collections::HashMap, sync::Mutex};

use lurq::core::Signal;

use super::lock;
use crate::{
    model::{Desk, PopOutPlace, Proportions, ScaledPlace, StreamName, Watching},
    view_model::ShellModel,
};

#[derive(Default)]
struct Windows {
    /// The streams that have one, in the order they were opened.
    of: Vec<StreamName>,
    /// Where the window of each watched stream is, or was last.
    places: HashMap<StreamName, ScaledPlace>,
    /// Where one was when it last opened, moved or changed its size.
    last: Option<ScaledPlace>,
}

impl Windows {
    /// Where the windows of the streams are, in the order they were opened.
    fn open(&self) -> Vec<PopOutPlace> {
        let of = self.of.iter();
        of.filter_map(|stream| self.places.get(stream).map(|it| it.place))
            .collect()
    }

    /// `stream` has a window, which is at `place` now.
    fn is_at(&mut self, stream: StreamName, place: ScaledPlace) {
        if self.places.insert(stream, place) != Some(place) {
            self.last = Some(place);
        }
    }
}

/// Not part of the state: the windows on the screen are the shell's, and
/// nothing is drawn from this.
pub(super) struct OwnWindows {
    windows: Mutex<Windows>,
    /// Counts the ones that closed: a stream that is put out again by then
    /// needs another.
    closed: Signal<u64>,
}

impl OwnWindows {
    pub(super) fn new() -> Self {
        Self {
            windows: Mutex::default(),
            closed: Signal::new(0),
        }
    }

    /// The streams of `watching` are watched: no place is kept of others.
    pub(super) fn keep(&self, watching: &Watching) {
        let places = &mut lock(&self.windows).places;
        places.retain(|stream, _| watching.get(*stream).is_some());
    }
}

impl ShellModel {
    /// Gives a window to each stream that is to be in one of its own and has
    /// none, and says where on `desk` each opens: where the window of that
    /// stream was, else where the last one was, and the first of all inside the
    /// bottom right corner of what is on a screen of the main window; but on no
    /// other window ([`Desk::opening`]).
    ///
    /// Whoever opens them calls it from its `render`, and is drawn again when
    /// there may be others. Nobody else calls it: what it names is opened.
    pub fn open_own_windows(&self, desk: &Desk<'_>) -> Vec<(StreamName, ScaledPlace)> {
        let own = &self.inner.watched.own_windows;
        let _closed = own.closed.get();
        let apart = self.popped_out().into_iter();
        let new: Vec<(StreamName, Proportions)> = {
            let windows = lock(&own.windows);
            let without = apart.filter(|stream| !windows.of.contains(stream));
            without
                .map(|stream| (stream, self.proportions_of(stream)))
                .collect()
        };
        let mut windows = lock(&own.windows);
        let placed = new.into_iter().map(|(stream, proportions)| {
            let before = windows.places.get(&stream).copied().or(windows.last);
            let opening = desk.opening(proportions, before, &windows.open());
            windows.of.push(stream);
            windows.is_at(stream, opening);
            windows.last = Some(opening);
            (stream, opening)
        });
        placed.collect()
    }

    /// The proportions of the picture of `stream`, where there is one already.
    pub(crate) fn proportions_of(&self, (owner, source): StreamName) -> Proportions {
        let picture = self.stream_surface(owner, source);
        picture.map_or_else(Proportions::default, |image| {
            Proportions::of(image.width(), image.height())
        })
    }

    /// The window of `stream` closes, and never shows it again.
    pub(crate) fn own_window_closes(&self, stream: StreamName) {
        let own = &self.inner.watched.own_windows;
        lock(&own.windows).of.retain(|other| *other != stream);
        own.closed.set(own.closed.get_untracked() + 1);
    }

    /// Remembers where on the desk the window of `stream` is. One that nobody
    /// opened for it (a fixture draws one of its own making) has no place to
    /// remember.
    pub(crate) fn own_window_is_at(&self, stream: StreamName, place: ScaledPlace) {
        let mut windows = lock(&self.inner.watched.own_windows.windows);
        if windows.of.contains(&stream) {
            windows.is_at(stream, place);
        }
    }

    /// Where the window of `stream` was when it last moved or changed its size:
    /// it opens there again. Kept for as long as the stream is watched.
    pub fn place_of_own_window(&self, stream: StreamName) -> Option<PopOutPlace> {
        let windows = lock(&self.inner.watched.own_windows.windows);
        windows.places.get(&stream).map(|it| it.place)
    }

    /// Where a window of a stream was last: that of another one opens there.
    /// `None` until one was open. Kept for as long as the client runs.
    pub fn last_own_window(&self) -> Option<PopOutPlace> {
        let windows = lock(&self.inner.watched.own_windows.windows);
        windows.last.map(|it| it.place)
    }
}
