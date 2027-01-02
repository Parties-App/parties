//! What a plugin of Parties is written with. `README.md` beside this crate
//! leads from nothing to a plugin that runs.
//!
//! A plugin is one value on the server and one for each page somebody has
//! open, and both are written the same way: something happened, and here is
//! what becomes of it.
//!
//! | | |
//! |---|---|
//! | [`Talk`] | The two types the parts speak to each other in |
//! | [`server::ServerPart`] | The server part: each event in order, alarms, members, settings, files |
//! | [`client::ClientPart`] | The client part: a state, what changes it, and the page that shows it |
//! | [`client::build`] | What a page is made of |
//! | [`text`] | Texts in the language of whoever reads them |
//! | [`testing`] | Both of them in a test, without Parties and without WebAssembly |
//! | [`plugin!`] | Makes the parts out of the types, at the end of `lib.rs` |
//!
//! One crate can be both parts: for the target `wasm32-wasip2` it becomes the
//! server part, for `wasm32-unknown-unknown` the client part, and for the
//! computer it is written on a library whose tests run.

pub mod client;
mod hash;
pub mod message;
pub mod server;
#[cfg(not(target_family = "wasm"))]
pub mod testing;
pub mod text;
#[doc(hidden)]
pub mod wit;

/// The plugin in `README.md` compiles.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;

pub use message::{NotAMessage, SendError, Talk};
pub use wit::types::{ActivityId, ChannelId, Member, MemberId, ViewId};

/// What a handler answers. Any error can be handed on with `?`.
pub type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Makes the parts of a plugin out of the types that are them. It stands once,
/// in the `lib.rs` of a crate of the kind `cdylib`:
/// `parties_plugin::plugin! { server: Server, client: Page }`. `README.md` has
/// it in its place.
///
/// For a server and a client part in crates of their own each names only
/// its own: `plugin! { server: Server }`.
#[macro_export]
macro_rules! plugin {
    (server: $server:ty, client: $client:ty $(,)?) => {
        $crate::plugin! { server: $server }
        $crate::plugin! { client: $client }
    };
    (server: $server:ty $(,)?) => {
        const _: () = {
            // The other targets compile the part and do not export it.
            const _: ::core::marker::PhantomData<$server> = ::core::marker::PhantomData;

            #[cfg(all(target_family = "wasm", target_os = "wasi"))]
            const _: () = {
                struct Part;

                impl $crate::wit::server::Guest for Part {
                    async fn run(
                        events: $crate::server::Events,
                    ) -> ::core::result::Result<(), ::std::string::String> {
                        $crate::server::run::<$server>(events).await
                    }
                }

        $crate::wit::server::export_server_part!(Part with_types_in $crate::wit::server);
            };
        };
    };
    (client: $client:ty $(,)?) => {
        const _: () = {
            const _: ::core::marker::PhantomData<$client> = ::core::marker::PhantomData;

            #[cfg(all(target_family = "wasm", target_os = "unknown"))]
            const _: () = {
                struct Part;

                ::std::thread_local! {
                    static STAGE: $crate::client::Stage<$client> = $crate::client::Stage::default();
                }

                impl $crate::wit::client::Guest for Part {
                    fn update(input: $crate::wit::client::Input) -> bool {
                        STAGE.with(|stage| stage.update(input))
                    }

                    fn page() -> ::std::vec::Vec<$crate::wit::client::parties::plugin::ui::Node> {
                        STAGE.with(|stage| stage.page())
                    }
                }

        $crate::wit::client::export_client_part!(Part with_types_in $crate::wit::client);
            };
        };
    };
}
