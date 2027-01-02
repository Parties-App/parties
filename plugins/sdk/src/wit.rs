//! What `build.rs` makes of `crates/parties-plugin-api/wit`. The comments there
//! are the documentation of the types.

/// What both parts name: members, texts, times. They can stand in a message of
/// a plugin too.
mod both {
    include!(concat!(env!("OUT_DIR"), "/types.rs"));
}

pub use both::parties::plugin::types;

/// The server part.
#[expect(clippy::all, reason = "generated, in the form of its generator")]
pub mod server {
    include!(concat!(env!("OUT_DIR"), "/server.rs"));
}

/// The client part.
#[expect(clippy::all, reason = "generated, in the form of its generator")]
pub mod client {
    include!(concat!(env!("OUT_DIR"), "/client.rs"));
}
