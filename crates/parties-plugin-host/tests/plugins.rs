//! `plugins/escape` against the sandbox (docs/architecture/21-plugins.md,
//! section 4), and `plugins/bell` in it as a plugin is meant to be.

mod common;
#[path = "common/straight.rs"]
mod made;

#[cfg(feature = "client")]
#[path = "plugins/bell.rs"]
mod bell;
#[path = "plugins/bounds.rs"]
mod bounds;
#[path = "plugins/faults.rs"]
mod faults;
#[path = "plugins/files.rs"]
mod files;
#[path = "plugins/folders.rs"]
mod folders;
#[path = "plugins/life.rs"]
mod life;
#[path = "plugins/memory.rs"]
mod memory;
#[path = "plugins/network.rs"]
mod network;
#[path = "plugins/party.rs"]
mod party;
#[path = "plugins/pipes.rs"]
mod pipes;
#[path = "plugins/quota.rs"]
mod quota;
#[path = "plugins/requests.rs"]
mod requests;
#[path = "plugins/sound.rs"]
mod sound;
#[path = "plugins/straight.rs"]
mod straight;
#[path = "plugins/strain.rs"]
mod strain;
#[path = "plugins/talk.rs"]
mod talk;
#[path = "plugins/web.rs"]
mod web;
