//! The client's log: `tracing` events on the standard error of the program.
//!
//! iOS keeps that for nobody. It is read by whoever starts the application
//! from a Mac (`xcrun simctl launch --console`, `xcrun devicectl device process
//! launch --console`), and lost when a finger starts it.
//!
//! What is never logged is what no client logs
//! (`docs/architecture/02-target-architecture.md` section 7): keys, recovery
//! phrases, join codes and links, PINs, message text, and the clipboard.
//!
//! Nothing of winit is logged, at any level (`parties_phone::log_rule`). Its
//! version for iOS warns of every event that comes while it draws and prints
//! the event whole: on an iPhone that was 100 to 270 lines a second while
//! something moved, in which what the client says was lost. The event of a key
//! has the text that was typed (read in the source of winit 0.30.13; no such
//! line was seen). Lost with them is little: mostly which of its calls do
//! nothing on iOS, or need a newer one.

use parties_phone::log_rule;

/// Sends the events of the process there, one line each with the time and
/// without colour codes. What a panic says goes there by itself.
pub(super) fn init() {
    let lines = tracing_subscriber::fmt::layer()
        .with_ansi(false)
        .with_writer(std::io::stderr);
    // Nobody else has set one: this is the first thing `run` does.
    let _ = tracing::subscriber::set_global_default(log_rule::subscriber(lines));
}
