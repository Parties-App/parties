//! The server part: one value for the whole party, which hears what happens
//! and answers.
//!
//! ```
//! use parties_plugin::server::{Event, EventOf, Party, ServerPart};
//! # struct Talk;
//! # impl parties_plugin::Talk for Talk { type FromPage = (); type FromServer = u64; }
//!
//! struct Server { rung: u64 }
//!
//! impl ServerPart for Server {
//!     type Talk = Talk;
//!     type Alarm = ();
//!
//!     fn start(party: &mut Party<Self>) -> parties_plugin::Result<Self> {
//!         Ok(Self { rung: party.load("rung")?.unwrap_or_default() })
//!     }
//!
//!     async fn hear(&mut self, event: EventOf<Self>, party: &mut Party<Self>) -> parties_plugin::Result {
//!         match event {
//!             Event::ViewOpened(view) => party.send(view.id, &self.rung)?,
//!             Event::Message(view, ()) => {
//!                 self.rung += 1;
//!                 party.save("rung", &self.rung)?;
//!                 party.send_all(view.activity, &self.rung)?;
//!             }
//!             _ => {}
//!         }
//!         Ok(())
//!     }
//! }
//! ```

mod alarms;
mod event;
mod files;
#[cfg(target_family = "wasm")]
mod outside;
mod party;
pub(crate) mod stage;

use std::future::Future;

#[cfg(not(target_family = "wasm"))]
use crate::testing::party::Outside;
#[cfg(target_family = "wasm")]
use outside::Outside;

pub use alarms::{MAX_ALARMS, TooManyAlarms};
pub use event::Event;
pub use files::{FileError, MAX_FILE_LEN, MAX_FILE_NAME_LEN};
pub use party::{MAX_MESSAGE_LEN, Party};
#[doc(hidden)]
#[cfg(target_family = "wasm")]
pub use stage::run;

pub use crate::wit::server::parties::plugin::activities::StartError;
pub use crate::wit::server::parties::plugin::chat::PostError;
pub use crate::wit::server::parties::plugin::events::{
    Activity, ChatMessage, Command, EndReason, Presence, SoundEnd, View,
};
pub use crate::wit::server::parties::plugin::party::{Channel, Right, RoleAnswer};
pub use crate::wit::server::parties::plugin::settings::Value;
pub use crate::wit::server::parties::plugin::views::PictureError;

use crate::{Result, Talk};

/// The events as the server gives them.
#[doc(hidden)]
#[cfg(target_family = "wasm")]
pub type Events = wit_bindgen::StreamReader<crate::wit::server::parties::plugin::events::Event>;

/// The [`Event`] of a server part.
pub type EventOf<S> = Event<<<S as ServerPart>::Talk as Talk>::FromPage, <S as ServerPart>::Alarm>;

/// The server part of a plugin.
///
/// One value serves every channel the plugin is on for. It lives as long as
/// the plugin is on, and gets each event when it is done with the one before.
pub trait ServerPart: Sized + 'static {
    /// What the parts of the plugin say to each other.
    type Talk: Talk;
    /// What an alarm is about ([`Party::wake_at`]), such as an activity and
    /// whose turn it is there. `()` is enough for one alarm.
    type Alarm: Ord + Clone + 'static;

    /// Begins a run: reads what the last one kept in the folder. The first
    /// event comes behind it and is [`Event::Configured`], so what depends on
    /// the settings is read there and nowhere else.
    ///
    /// # Errors
    ///
    /// Ends the run. The owner of the party sees why, and the server tries
    /// again after a while.
    fn start(party: &mut Party<Self>) -> Result<Self>;

    /// Something happened. Write it as `async fn hear`.
    ///
    /// The next event waits until this is done; nothing is lost meanwhile. A
    /// plugin that takes none for 30 seconds while some wait is taken for dead.
    ///
    /// # Errors
    ///
    /// Are written into the log of the plugin, and the next event comes. What
    /// this one changed already stays so. A panic is something else: it ends
    /// the run, and the next one knows only what is in the folder.
    fn hear(
        &mut self,
        event: EventOf<Self>,
        party: &mut Party<Self>,
    ) -> impl Future<Output = Result>;
}
