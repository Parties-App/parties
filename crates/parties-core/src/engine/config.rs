//! What an engine is started with.

use core::time::Duration;
use std::path::PathBuf;

use parties_transport::ClientConfig;
use tokio::runtime::Handle;

use crate::limits::plugin_admin::INCLUDED_INSTALL_TIMEOUT;
use crate::limits::{BULK_TIMEOUT, PART_TIME, REQUEST_TIMEOUT};
use crate::query::QueryPolicy;
use crate::reconnect::ReconnectPolicy;
use crate::resolve::Resolver;

/// How an engine is set up. The defaults are those of the documents.
#[derive(Clone, Debug)]
pub struct EngineConfig {
    /// The configuration of the transport: the profile of the protocol,
    /// keep-alive, the handshake timeout.
    pub transport: ClientConfig,
    /// When a session comes back by itself.
    pub reconnect: ReconnectPolicy,
    /// How long a request waits for its response.
    pub request_timeout: Duration,
    /// How long a bulk request may take.
    pub bulk_timeout: Duration,
    /// How long the server may take to install a plugin it comes with, which
    /// is a request that waits for its disk.
    pub included_install_timeout: Duration,
    /// How long a part of a plugin may take, beside the time its length has
    /// ([`PART_SLOWEST_RATE`](crate::limits::PART_SLOWEST_RATE)).
    pub part_timeout: Duration,
    /// The times of the server query: how often the saved parties are
    /// asked, how long a query waits, how long an answer is held.
    pub queries: QueryPolicy,
    /// How the name of a host becomes addresses, for a connect, a
    /// reconnect and a server query: the system's resolver by default.
    pub resolver: Resolver,
    /// The runtime the sessions run on. `None` takes the runtime
    /// [`Engine::with_config`](crate::Engine::with_config) is called in.
    pub runtime: Option<Handle>,
    /// The folder of the pictures kept on disk ([`crate::cache`]): the
    /// profile pictures of others, the attachments that are shown in place
    /// and the parts of plugins, so that they are not fetched again by the
    /// next run. The
    /// engine creates it when it first writes, and writes nowhere else.
    /// `None`, the default, keeps nothing on disk: a bot, a test.
    pub picture_cache: Option<PathBuf>,
    /// The folder where the engine writes down which code of a plugin it
    /// compiles or runs, for as long as it does. When it finds a note of a
    /// client that ended meanwhile, the page of that code does not open
    /// without the word of the person ([`crate::plugin_page`]). A folder of
    /// its own, which several clients may have at a time; the engine creates
    /// it. `None`, the default, writes nothing and finds nothing.
    pub page_notes: Option<PathBuf>,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            transport: ClientConfig::default(),
            reconnect: ReconnectPolicy::DEFAULT,
            request_timeout: REQUEST_TIMEOUT,
            bulk_timeout: BULK_TIMEOUT,
            included_install_timeout: INCLUDED_INSTALL_TIMEOUT,
            part_timeout: PART_TIME,
            queries: QueryPolicy::DEFAULT,
            resolver: Resolver::system(),
            runtime: None,
            picture_cache: None,
            page_notes: None,
        }
    }
}
