//! The bounds on what those who administer a party do with its plugins
//! ([`crate::plugins`]).
//!
//! | Bound | What happens when it is reached |
//! |---|---|
//! | [`PLUGIN_LIST_INTERVAL`] | Whoever shows the plugins asks for them again |
//! | [`PLUGIN_READ_TIMEOUT`] | A file that is not read by then is refused with `TimedOut`. A thread that hangs in it keeps the place, and every file after it ends so too |
//! | [`PLUGIN_ANNOUNCE_TRIES`], [`PLUGIN_ANNOUNCE_AGAIN`] | A package is refused with [`AnotherOnItsWay`](crate::AddPluginError::AnotherOnItsWay) |
//! | [`INCLUDED_INSTALL_TIMEOUT`] | Adding one that comes with the server fails with `TimedOut`. The server may install it all the same |
//! | One file is read at a time | The next one waits, within its own time |
//! | 64 MiB a package (the protocol) | A longer file is refused before more of it is read |

use core::time::Duration;

use super::TRANSFER_STALL_TIMEOUT;

/// How often the list of the plugins is asked for while somebody sees it.
pub const PLUGIN_LIST_INTERVAL: Duration = Duration::from_secs(10);

/// How often a package is announced while another is on its way.
pub const PLUGIN_ANNOUNCE_TRIES: u32 = 10;

/// How long after the time before.
pub const PLUGIN_ANNOUNCE_AGAIN: Duration = Duration::from_millis(200);

/// How long the server may take to install a plugin it comes with. What it does
/// with a package that was sent may take [`TRANSFER_STALL_TIMEOUT`]; here it
/// reads and copies the file before that, which gets as long again.
pub const INCLUDED_INSTALL_TIMEOUT: Duration = TRANSFER_STALL_TIMEOUT.saturating_mul(2);

/// How long the package of a plugin may take to be read and checked, with the
/// wait for one before it. A drive in the network may never answer.
pub const PLUGIN_READ_TIMEOUT: Duration = Duration::from_secs(60);
