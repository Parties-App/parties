//! Texas hold'em for the people in a room (docs/architecture/21-plugins.md,
//! section 11). One activity is one table with nine seats.
//!
//! | | |
//! |---|---|
//! | `talk` | What a page says and is told. What is secret is decided here |
//! | `settings` | What the owner of the party set, and how the blinds grow |
//! | `session` | Who has won and lost what: all that is kept in a file |
//! | `table` | The table: who sits, whose turn it is, and when something happens by itself. It is told the time and has no clock |
//! | `server` | Brings the table what happens in the party, and the pages what happens at the table |
//! | `page` | What one sees of the table, and what one can press. It knows what the server part said last, and the rules not at all |
//!
//! The rules of one hand are a crate of their own, `poker-rules`.

mod page;
mod server;
mod session;
mod settings;
mod table;
mod talk;
#[cfg(test)]
mod tests;

parties_plugin::plugin! { server: server::Server, client: page::Page }
