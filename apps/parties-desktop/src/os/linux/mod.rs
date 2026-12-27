//! The services of the client on Linux, as far as there are any
//! (`docs/architecture/19-linux-client.md` has the plan for the rest).
//!
//! | Module | What it is |
//! |---|---|
//! | [`clipboard`] | The clipboard, held open while the client runs |
//! | [`display`] | X11 for the window wherever it is there, and the environment for the programs the client starts |
//! | [`monitors`] | Which places are on a monitor |
//! | [`opener`] | Opens an address or a folder with the program the desktop has for it |
//! | [`tray`] | No tray yet: a close of the window quits |

pub mod clipboard;
pub mod display;
pub mod monitors;
pub mod opener;
pub mod tray;

#[cfg(test)]
mod tests;
