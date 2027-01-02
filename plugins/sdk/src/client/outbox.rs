//! What the page says and the client does not take yet.

use std::collections::VecDeque;

use super::Outside;
use crate::message::SendError;

/// The most bytes of a message to the server part.
pub const MAX_MESSAGE_LEN: usize = 16 * 1024;
/// The most messages that wait to be sent, 1 MiB at the very most.
pub const MAX_WAITING: usize = 64;
/// How long until it is tried again. That all pages of a member say too much
/// passes without a word of the client; that the server part has room again is
/// told ([`Outbox::go_on`] is called at once then).
const AGAIN_AFTER_MS: u64 = 100;

#[derive(Default)]
pub(super) struct Outbox {
    waiting: VecDeque<Vec<u8>>,
    again_at: Option<u64>,
}

impl Outbox {
    pub(super) fn len(&self) -> usize {
        self.waiting.len()
    }

    /// When to try again.
    pub(super) fn again_at(&self) -> Option<u64> {
        self.again_at
    }

    /// Sends it, or keeps it behind what waits already.
    pub(super) fn send(&mut self, data: Vec<u8>, outside: &Outside) -> Result<(), SendError> {
        if self.waiting.is_empty() && outside.send(&data) {
            return Ok(());
        }
        if self.waiting.len() >= MAX_WAITING {
            return Err(SendError::Full);
        }
        self.waiting.push_back(data);
        if self.again_at.is_none() {
            self.again_at = Some(outside.now() + AGAIN_AFTER_MS);
        }
        Ok(())
    }

    /// Sends what waits, until the client takes no more.
    pub(super) fn go_on(&mut self, outside: &Outside) {
        while let Some(first) = self.waiting.front() {
            if !outside.send(first) {
                self.again_at = Some(outside.now() + AGAIN_AFTER_MS);
                return;
            }
            self.waiting.pop_front();
        }
        self.again_at = None;
    }
}
