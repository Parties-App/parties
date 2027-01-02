//! The parts of a plugin in a test, as plain values of Rust: no Parties, no
//! WebAssembly, no waiting. What happens the test says, the clock is in its
//! hand, and chance is the same in every run.
//!
//! - [`TestServer`] is the server part alone;
//! - [`TestPage`] is one page alone. Each page it makes is checked by the rules
//!   a client checks with;
//! - [`TestRoom`] has both, and brings each what the other says.
//!
//! ```
//! # use parties_plugin::client::{build, Client, ClientPart, Context, Event, EventOf, Node};
//! # use parties_plugin::server::{self, Party, ServerPart};
//! # struct Talk;
//! # impl parties_plugin::Talk for Talk { type FromPage = (); type FromServer = u64; }
//! # struct Server(u64);
//! # impl ServerPart for Server {
//! #     type Talk = Talk;
//! #     type Alarm = ();
//! #     fn start(party: &mut Party<Self>) -> parties_plugin::Result<Self> {
//! #         Ok(Self(party.load("rung")?.unwrap_or_default()))
//! #     }
//! #     async fn hear(&mut self, event: server::EventOf<Self>, party: &mut Party<Self>) -> parties_plugin::Result {
//! #         if let server::Event::Message(view, ()) = event {
//! #             self.0 += 1;
//! #             party.save("rung", &self.0)?;
//! #             party.send_all(view.activity, &self.0)?;
//! #         }
//! #         Ok(())
//! #     }
//! # }
//! # struct Page(u64);
//! # impl ClientPart for Page {
//! #     type Talk = Talk;
//! #     type Act = ();
//! #     fn open(_: &mut Client<Self>) -> Self { Self(0) }
//! #     fn update(&mut self, event: EventOf<Self>, client: &mut Client<Self>) {
//! #         match event {
//! #             Event::Said(rung) => self.0 = rung,
//! #             Event::Act(()) => client.send(&()).expect("room"),
//! #             _ => {}
//! #         }
//! #     }
//! #     fn page(&self, _: &Context) -> Node<()> {
//! #         let rang = build::text(format!("It rang {} times", self.0));
//! #         build::column().with(rang).with(build::button("Ring", ())).into()
//! #     }
//! # }
//! use parties_plugin::testing::{TestParty, TestRoom};
//!
//! let mut room = TestRoom::<Server, Page>::new(TestParty::new());
//! let olena = room.open(1);
//! let frost = room.open(2);
//! room.at(olena, |page| page.press("Ring"));
//! assert!(room.page(frost).shows("It rang 1 times"));
//! ```
//!
//! # What a test like this does not see
//!
//! - How the page looks. What is checked is that a client would take it.
//! - The package. Nobody reads `plugin.toml` here: whether it asks for the
//!   capability the server part needs, which settings there are and what they are
//!   without a value, in which kinds of channel an activity can be, and how many
//!   of them in one. A test says what the settings and the channels are.
//!   `parties-pack` checks the manifest and the files, and nobody checks that a
//!   message, a picture or a symbol a page names is there.
//! - The sandbox: memory, time, the network, the room for files and the disk
//!   under them.
//! - How much may be done in a while, but for the sounds of a page
//!   ([`TestPage::cues`]): messages of a page and to it, pictures, lines of an
//!   activity, messages in the chat, activities that are started, and commands
//!   that wait. A test can say that the client takes nothing for a while
//!   ([`TestPage::takes_nothing`]).
//! - When a page is made. Here that is after every event; a client asks for 30 in
//!   a second at most, and leaves out those between.
//! - That the server ends something by itself: an activity nobody is at, and the
//!   pages of a member who left.
//! - Whatever is written with `cfg(target_family = "wasm")`.

mod node;
pub(crate) mod party;
mod room;
pub(crate) mod screen;
mod server;

#[cfg(test)]
pub(crate) use node::checked;
pub use party::{Post, TestParty};
pub use room::TestRoom;
pub use screen::TestPage;
pub use server::TestServer;

use std::cell::Cell;
use std::rc::Rc;

use crate::text::{ArgumentValue, Text};

/// When every test begins: some day in 2026.
const BEGINNING_MS: u64 = 1_790_000_000_000;

/// The time of the party. Everybody in a room looks at the same one.
#[derive(Clone)]
pub(crate) struct Clock(Rc<Cell<u64>>);

impl Default for Clock {
    fn default() -> Self {
        Self(Rc::new(Cell::new(BEGINNING_MS)))
    }
}

impl Clock {
    fn now(&self) -> u64 {
        self.0.get()
    }

    /// Never backwards.
    pub(crate) fn go_to(&self, at_ms: u64) {
        self.0.set(at_ms.max(self.now()));
    }
}

/// How often something may cause something else before it is taken for endless.
const MAX_ROUNDS: usize = 10_000;

/// A text as a test reads it: a plain one as it is, and a message as
/// `rang-last(who: 7, count: 3)`.
#[must_use]
pub fn read(text: &Text) -> String {
    let message = match text {
        Text::Plain(text) => return text.clone(),
        Text::Message(message) => message,
    };
    if message.arguments.is_empty() {
        return message.id.clone();
    }
    let arguments = message.arguments.iter().map(|argument| {
        let value = match &argument.value {
            ArgumentValue::Text(text) => text.clone(),
            ArgumentValue::Number(number) => number.to_string(),
            ArgumentValue::Member(member) => member.to_string(),
            ArgumentValue::Moment(moment) => moment.at_ms.to_string(),
        };
        format!("{}: {value}", argument.name)
    });
    let arguments: Vec<String> = arguments.collect();
    format!("{}({})", message.id, arguments.join(", "))
}

#[cfg(test)]
mod tests;
