//! What is known about a plugin without running one
//! (docs/architecture/21-plugins.md).
//!
//! - `wit/` is the interface between Parties and a plugin, the source of
//!   truth for names and types;
//! - [`Manifest`] is `plugin.toml`, [`NetworkRule`] an entry of it that says
//!   where a plugin may connect to;
//! - [`Package`] is a `.pplug` file, read and checked as a whole;
//! - [`Part`] is one of the up to three files a server makes of a package for
//!   the clients, and [`Face`], [`Assets`] and [`Code`] read them back;
//! - [`Texts`] are the languages of a plugin, and put its messages together;
//! - [`page`] is a page as a client draws it, with the rules it is held to and
//!   what differs from the one before;
//! - [`pack`] makes a package of a folder, for the program
//!   `parties-pack` (`apps/parties-pack`).
//!
//! The server installs with this crate and the client reads parts with it, so
//! no rule is written twice. It runs nothing, connects to nothing and, except
//! for [`Package::open`] and [`pack`], touches no file.
//!
//! Everything it reads may come from a stranger. Every size is compared with
//! its limit ([`limits`]) before anything is allocated for it.

mod archive;
mod component;
mod cost;
mod fault;
#[cfg(feature = "fuzzing")]
pub mod fuzzing;
pub mod limits;
mod line;
pub mod manifest;
mod media;
mod message;
mod named;
mod network;
pub mod pack;
mod package;
pub mod page;
mod parts;
mod place;
mod shown;
mod texts;
mod version;

pub use archive::ArchiveError;
pub use component::{ComponentError, check_client};
pub use cost::{CostError, check_cost};
pub use line::LineError;
pub use manifest::{Manifest, ManifestError};
pub use media::{PictureError, SoundError, read_sound};
pub use message::{Spent, TextValue, Texts};
pub use named::NamedTexts;
pub use network::{Host, HostError, NetworkRule, NetworkRuleError, Target, Transport};
pub use package::{Package, PackageError};
pub use parts::{Assets, Code, Face, Part, Parts};
pub use texts::TextsError;
pub use version::{ApiVersion, is_older};
