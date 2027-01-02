//! The client around the page, in its sandbox. In a test there is
//! `testing/screen.rs` in its place.

use crate::wit::client::parties::plugin::{client, time};

#[derive(Default)]
pub(crate) struct Outside;

impl Outside {
    pub(crate) fn now(&self) -> u64 {
        time::now()
    }

    pub(crate) fn send(&self, data: &[u8]) -> bool {
        client::send(data)
    }

    pub(crate) fn wake_after(&self, ms: u32) {
        client::wake_after(ms);
    }

    pub(crate) fn cue(&self, sound: &str) -> bool {
        client::cue(sound)
    }
}
