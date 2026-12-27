//! What the stage of a room does for the pointer and the keyboard when it
//! shows something else than before ([`Follows`]).

use std::sync::{
    Mutex, MutexGuard, PoisonError,
    atomic::{AtomicBool, Ordering},
};

use lurq::{
    app::{
        ctx::{Ctx, FocusHandle},
        events::ScrollEvent,
    },
    components::Column,
    core::ElementRef,
};

use crate::{
    components::surface::FILL,
    model::{StreamName, StreamSource, UserId, VoiceRoom},
    view_model::{
        ShellModel,
        watched::{Stood, in_its_place},
    },
};

/// What the stage shows, by name.
#[derive(Clone, PartialEq)]
struct Shown {
    /// The canvas and the strip, and not the tiles of the room.
    watched: bool,
    streams: Vec<StreamName>,
    people: Vec<UserId>,
    /// The share of the user whose diagnostics are open: the button on its tile
    /// closes them.
    diagnosed: Option<StreamSource>,
}

/// Follows what the stage shows from one render to the next.
///
/// A tile that came under a resting pointer, or moved there, is nothing the
/// pointer went to, nor is a button on it that does something else by now: it
/// waits for a move. What a press of the pointer brought
/// is guarded by that press. The canvas and the strip look after themselves
/// for as long as they are there.
///
/// The keyboard stays in the stage when what it was on goes. Where a key
/// pressed a button of a stream it goes to that stream. From the tile of a
/// stream that ends it goes to the one that has its place in the order now,
/// from another tile to the next stop of Tab, and where the canvas and the
/// tiles change places by themselves, to the first stop of what came.
pub(super) struct Follows {
    model: ShellModel,
    focus: FocusHandle,
    /// What is under the header.
    stage: ElementRef,
    shown: Mutex<Option<Shown>>,
    stood: Stood,
    /// The tiles gave their place to the canvas, or took it.
    turned: AtomicBool,
    /// Where the keyboard goes should what it was on be gone.
    leads_to: Mutex<Option<LeadsTo>>,
}

/// Where the keyboard goes when it is nowhere in the stage any more.
#[derive(Clone)]
enum LeadsTo {
    /// The next stop of Tab.
    Onward,
    /// The first stop in an element.
    Into(ElementRef),
}

impl Follows {
    pub(super) fn new(ctx: &Ctx) -> Self {
        Self {
            model: ctx.props::<ShellModel>().clone(),
            focus: ctx.focus_handle(),
            stage: ctx.props::<ShellModel>().stage_area(),
            shown: Mutex::default(),
            stood: Stood::default(),
            turned: AtomicBool::new(false),
            leads_to: Mutex::default(),
        }
    }

    fn shown(&self) -> MutexGuard<'_, Option<Shown>> {
        self.shown.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn leads_to(&self) -> MutexGuard<'_, Option<LeadsTo>> {
        self.leads_to.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn has_the_keyboard(&self) -> bool {
        let ringed = self.stage.focus_visible_within_signal();
        ringed.get_untracked()
    }

    /// The stage is about to be drawn, with the tiles of `room` or with what
    /// is `watched` of it.
    pub(super) fn draws(&self, room: &VoiceRoom, watched: bool) {
        let now = Shown {
            watched,
            streams: room
                .streams
                .iter()
                .map(|it| (it.owner, it.source))
                .collect(),
            people: room.members.iter().map(|member| member.user).collect(),
            diagnosed: self.model.diagnostics().share.map(|share| share.source),
        };
        self.stood.before(self.model.room_tile_under_pointer());
        let before = self.shown().replace(now.clone());
        let before = before.filter(|before| *before != now);
        if let Some(before) = &before
            && before.diagnosed != now.diagnosed
            && !watched
        {
            self.own_button_changed([before.diagnosed, now.diagnosed]);
        }
        let place = before.as_ref().map(|before| {
            let turned = before.watched != now.watched;
            (turned, self.place_of_the_keyboard(before, &now))
        });
        self.model.keep_room_tiles(&now.streams);
        let Some((turned, place)) = place else {
            return;
        };
        if turned {
            self.turned.store(true, Ordering::Relaxed);
        }
        let had_it = turned && !watched && self.model.goes_on_from_under_the_screen();
        if !watched && let Some(tile) = self.model.takes_the_keyboard() {
            *self.leads_to() = Some(LeadsTo::Into(tile));
            return;
        }
        // The strip brings it to a stream that a key put on the canvas.
        let followed = self.model.followed_by_the_keyboard();
        let followed = followed.is_some_and(|stream| self.model.canvas().contains(&stream));
        if (turned || !watched) && !followed && (had_it || self.has_the_keyboard()) {
            *self.leads_to() = Some(place);
        }
    }

    /// The button on the tile of one of `shares` of the user, or of both, does
    /// the opposite now.
    fn own_button_changed(&self, shares: [Option<StreamSource>; 2]) {
        let me = self.model.me().user;
        let under = self.model.room_tile_under_pointer();
        let on_it =
            under.is_some_and(|((owner, source), _)| owner == me && shares.contains(&Some(source)));
        if on_it && !self.model.pointer_changed_it() {
            self.model.wait_for_a_move();
        }
    }

    /// Where the keyboard goes from what it is on, now that the stage shows
    /// `now` instead of `before`.
    fn place_of_the_keyboard(&self, before: &Shown, now: &Shown) -> LeadsTo {
        if before.watched != now.watched {
            return LeadsTo::Into(self.stage.clone());
        }
        let ringed = |name: &StreamName| {
            let tile = self.model.tile_in_room(*name);
            tile.focus_visible_within_signal().get_untracked()
        };
        let on = before.streams.iter().position(ringed);
        let next = on.and_then(|on| in_its_place(&before.streams, on, &now.streams));
        next.map_or(LeadsTo::Onward, |name| {
            LeadsTo::Into(self.model.tile_in_room(name))
        })
    }

    /// What is drawn under the header goes in here. The tiles are scrolled with
    /// the wheel; the strip hears its own.
    pub(super) fn around(&self, watched: bool) -> Column {
        let stage = Column::new().width(FILL).height(FILL);
        let stage = stage.ref_element(self.stage.clone());
        if watched {
            return stage;
        }
        let model = self.model.clone();
        stage.on_wheel(move |_: ScrollEvent| model.turned_by_hand())
    }

    /// The stage is laid out as it was drawn last. Only now the toolkit gives the
    /// keyboard to a tile that was behind the whole screen.
    pub(super) fn laid_out(&self) {
        let under = || self.model.room_tile_under_pointer();
        let changed = self.stood.changed(under);
        let turned = self.turned.swap(false, Ordering::Relaxed);
        let watched = self.shown().as_ref().is_some_and(|shown| shown.watched);
        // The place of a tile is known still while the canvas hides it.
        let waits = match turned {
            true => !self.model.just_pointed(watched),
            false => !watched && changed,
        };
        if waits {
            self.model.wait_for_a_move();
        }
        let leads_to = self.leads_to().take();
        let leads_to = leads_to.filter(|_| !self.has_the_keyboard());
        match leads_to.filter(|_| self.model.may_lead_the_keyboard()) {
            Some(LeadsTo::Onward) => self.focus.focus_onward(),
            Some(LeadsTo::Into(place)) => {
                // The user's own tile may have nothing to press: then the
                // keyboard goes on to what follows.
                self.focus.focus_onward();
                self.focus.focus_visible(&place);
            }
            None => {}
        }
    }
}
