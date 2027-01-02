//! The client part: one value for each page somebody has open. It has a
//! state, hears what happened, and says what the page is.
//!
//! ```
//! use parties_plugin::client::build::{button, column, text};
//! use parties_plugin::client::{Client, ClientPart, Context, Event, EventOf, Node};
//! # struct Talk;
//! # impl parties_plugin::Talk for Talk { type FromPage = (); type FromServer = u64; }
//!
//! struct Page { rung: u64 }
//!
//! #[derive(Clone)]
//! enum Act { Ring }
//!
//! impl ClientPart for Page {
//!     type Talk = Talk;
//!     type Act = Act;
//!
//!     fn open(_client: &mut Client<Self>) -> Self {
//!         Self { rung: 0 }
//!     }
//!
//!     fn update(&mut self, event: EventOf<Self>, client: &mut Client<Self>) {
//!         match event {
//!             Event::Said(rung) => self.rung = rung,
//!             Event::Act(Act::Ring) => {
//!                 // That so many wait is for the next press to change.
//!                 let _ = client.send(&());
//!             }
//!             _ => {}
//!         }
//!     }
//!
//!     fn page(&self, _context: &Context) -> Node<Act> {
//!         column()
//!             .with(text(format!("It rang {} times", self.rung)))
//!             .with(button("Ring", Act::Ring))
//!             .into()
//!     }
//! }
//! ```

mod elements;
mod handlers;
mod keys;
mod lay;
mod limits;
mod node;
mod outbox;
#[cfg(target_family = "wasm")]
mod outside;
mod stage;
mod style;

use std::rc::Rc;

#[cfg(not(target_family = "wasm"))]
use crate::testing::screen::Outside;
#[cfg(target_family = "wasm")]
use outside::Outside;

pub use crate::wit::client::Context;
pub use handlers::PRESS_MEANT_BEFORE_MS;
pub use node::{Any, Node};
pub use outbox::{MAX_MESSAGE_LEN, MAX_WAITING};
#[doc(hidden)]
pub use stage::Stage;

use crate::Member;
use crate::message::{NotAMessage, SendError, Talk, write};
use outbox::Outbox;

/// What a page is made of, and how it looks.
pub mod build {
    pub use super::elements::{
        avatar, button, button_with_picture, column, countdown, divider, field, given, icon, image,
        left, link, packed, progress, row, scene, scroll, slider, sortable, stack, stopwatch, text,
        toggle,
    };
    pub use super::style::{linear, motion, place, radial, rgb, rgba, share};
    pub use crate::wit::client::parties::plugin::ui::{
        Align, Axis, Color, Curve, Fill, Justify, Length, Motion, Picture, Place, Shadow,
        TextAlign, TextRole, ThemeColor, Weight,
    };
}

/// The [`Event`] of a client part.
pub type EventOf<C> = Event<<<C as ClientPart>::Talk as Talk>::FromServer, <C as ClientPart>::Act>;

/// The client part of a plugin.
pub trait ClientPart: Sized + 'static {
    /// What the parts of the plugin say to each other.
    type Talk: Talk;
    /// What somebody can do on a page. A button carries one of them, and it
    /// comes back with [`Event::Act`] when it is pressed.
    type Act: Clone + 'static;

    /// The page was opened. What there is to show comes from the server part,
    /// which hears of it at the same time.
    fn open(client: &mut Client<Self>) -> Self;

    /// Something happened. The page is made anew after it, unless
    /// [`Client::same_page`] is called.
    fn update(&mut self, event: EventOf<Self>, client: &mut Client<Self>);

    /// The page as it is now. It is asked for 30 times a second at most, and
    /// only what differs from the last one is drawn.
    fn page(&self, context: &Context) -> Node<Self::Act>;
}

/// Something happened to a page. What the server part says is an `M`, and what
/// somebody does on the page an `A`.
#[derive(Clone, Debug, PartialEq)]
pub enum Event<M, A> {
    /// The server part said this.
    Said(M),
    /// The server part sent what is no message of this plugin, which only one
    /// that is not written with this crate does.
    Garbled(NotAMessage),
    /// Somebody did this on the page.
    Act(A),
    /// The time of [`Client::wake_after`] is over.
    Woke,
    /// The [`Context`] changed: the size of the page, its language, the theme,
    /// whether it is seen.
    Context,
    /// The names of the members the page names, once it does and when one of
    /// them changes. Whoever shows an [`avatar`](build::avatar) or names a
    /// member in a [`message`](crate::text::message) does not need them.
    Members(Vec<Member>),
}

/// The client around a page.
pub struct Client<C: ClientPart> {
    outside: Rc<Outside>,
    context: Context,
    outbox: Outbox,
    /// When the plugin wants to be woken.
    wake_at: Option<u64>,
    /// For when the client was asked.
    asked_for: Option<u64>,
    is_new_page: bool,
    part: std::marker::PhantomData<C>,
}

impl<C: ClientPart> Client<C> {
    /// Who looks at the page, in which language, how large it is, and how it
    /// is used.
    #[must_use]
    pub fn context(&self) -> &Context {
        &self.context
    }

    /// Milliseconds since the Unix epoch, as everybody in the party has them.
    #[must_use]
    pub fn now(&self) -> u64 {
        self.outside.now()
    }

    /// Says something to the server part. What does not go now, because the
    /// server part is behind or the pages of this member say too much, waits
    /// here and goes by itself, in order.
    ///
    /// # Errors
    ///
    /// A [`SendError`]: [`Full`](SendError::Full) when [`MAX_WAITING`]
    /// messages wait. Then this one is not among them.
    pub fn send(&mut self, message: &<C::Talk as Talk>::FromPage) -> Result<(), SendError> {
        let data = write(message, MAX_MESSAGE_LEN)?;
        self.outbox.send(data, &self.outside)
    }

    /// How many messages wait to be sent.
    #[must_use]
    pub fn waiting(&self) -> usize {
        self.outbox.len()
    }

    /// Asks for [`Event::Woke`] after so many milliseconds, 33 at least, once.
    /// A later call takes the place of an earlier one. A clock and a progress
    /// on the page go on without this.
    pub fn wake_after(&mut self, ms: u32) {
        self.wake_at = Some(self.now() + u64::from(ms));
    }

    /// Plays a sound of the package, by its path below `assets/`: `bell.wav`.
    /// Whether the client takes it: that is four at once and four a second, and
    /// one in ten seconds while nobody sees the page ([`Context::seen`]), those
    /// included that the page had before its connection was lost. That nobody
    /// sees it counts at once, also where [`Event::Context`] is still on its
    /// way. One that is not taken is not heard later either: ask again for what
    /// should be heard all the same. Whether the user has sounds on is not said.
    pub fn cue(&self, sound: &str) -> bool {
        self.outside.cue(sound)
    }

    /// Nothing that can be seen changed: no page has to be made for this
    /// event.
    pub fn same_page(&mut self) {
        self.is_new_page = false;
    }
}

#[cfg(test)]
mod tests;
