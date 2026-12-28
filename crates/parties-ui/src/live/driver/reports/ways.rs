//! The ways to messages of reports that are being gone at the moment: several
//! can lead into the same chat, which is opened for them and closed once.

use std::collections::BTreeMap;

use crate::live::source::SessionKey;

/// A channel of a session.
type Chat = (SessionKey, u64);

/// The chats somebody is on the way into. No more than the effects that run
/// at once.
#[derive(Debug, Default)]
pub(in crate::live::driver) struct Ways(BTreeMap<Chat, Way>);

#[derive(Debug, Default)]
struct Way {
    /// How many are going.
    going: usize,
    /// The chat was opened for one of them, and not by the window.
    opened: bool,
    /// One of them arrived: the window has the chat now, and says itself when
    /// it does not want it.
    arrived: bool,
    /// Nobody wants the chat but those who are still going.
    leave: bool,
}

impl Ways {
    /// Somebody sets out, for whom the chat has to be opened if it
    /// `is_closed`. Whether it is one that was opened for such a way.
    pub(super) fn begin(&mut self, chat: Chat, is_closed: bool) -> bool {
        let way = self.0.entry(chat).or_default();
        way.going += 1;
        way.opened |= is_closed;
        way.opened
    }

    /// Somebody's way is over, at the message or not. Whether the chat is to
    /// be closed: it was opened for nothing, and nobody else is going there.
    pub(super) fn end(&mut self, chat: Chat, arrived: bool) -> bool {
        let Some(way) = self.0.get_mut(&chat) else {
            return false;
        };
        way.going = way.going.saturating_sub(1);
        way.arrived |= arrived;
        way.leave = !arrived && (way.leave || !way.arrived);
        let closes = way.going == 0 && way.leave && way.opened;
        if way.going == 0 {
            self.0.remove(&chat);
        }
        closes
    }

    /// The window does not want the chat that was opened for a way. Whether
    /// it is to be closed now: with somebody still going there it is closed
    /// when their way is over.
    pub(super) fn leave(&mut self, chat: Chat) -> bool {
        let way = self.0.get_mut(&chat);
        way.map(|way| way.leave = true).is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHAT: Chat = (SessionKey(1), 7);

    #[test]
    fn a_way_that_ends_nowhere_closes_the_chat_it_opened() {
        let mut ways = Ways::default();
        assert!(ways.begin(CHAT, true));
        assert!(ways.end(CHAT, false));
        // One that was open before is not its to close.
        assert!(!ways.begin(CHAT, false));
        assert!(!ways.end(CHAT, false));
        assert!(ways.0.is_empty(), "nothing is held of what is over");
    }

    #[test]
    fn a_chat_somebody_is_still_going_to_stays_open() {
        let mut ways = Ways::default();
        ways.begin(CHAT, true);
        // The first has opened it already.
        assert!(ways.begin(CHAT, false), "it is there for these two only");
        assert!(!ways.end(CHAT, false), "the second is on the way");
        assert!(ways.end(CHAT, false), "nobody is any more");

        ways.begin(CHAT, true);
        ways.begin(CHAT, false);
        assert!(!ways.end(CHAT, false));
        assert!(!ways.end(CHAT, true), "the second arrived");
    }

    #[test]
    fn a_chat_somebody_arrived_in_is_the_windows_to_close() {
        let mut ways = Ways::default();
        ways.begin(CHAT, true);
        ways.begin(CHAT, false);
        assert!(!ways.end(CHAT, true));
        assert!(!ways.end(CHAT, false), "the window shows it");

        // The window does not want it, and closes it once nobody is going.
        ways.begin(CHAT, true);
        ways.begin(CHAT, false);
        assert!(!ways.end(CHAT, true));
        assert!(!ways.leave(CHAT));
        assert!(ways.end(CHAT, false));
        assert!(ways.leave(CHAT), "at once when nobody is");
    }

    #[test]
    fn another_channel_is_another_way() {
        let mut ways = Ways::default();
        ways.begin(CHAT, true);
        ways.begin((SessionKey(1), 8), true);
        assert!(ways.end(CHAT, false));
    }
}
