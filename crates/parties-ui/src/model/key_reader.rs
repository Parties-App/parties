//! Who reads the keys of the shortcuts: without anybody the pages say so
//! instead of offering what would do nothing.

use super::{Hotkeys, InputMode};
use crate::msg;

/// Who reads the keys of the shortcuts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum KeyReader {
    /// The client, whatever is in front.
    #[default]
    Everywhere,
    /// The client, but only while its window is in front, until the user of
    /// the system allows more: a Mac. Known only of a time when a shortcut
    /// was in force: nothing reads the keys without one.
    InFront,
    /// The client, but only while its window is in front, for as long as it
    /// runs: a desktop on Linux that passes the keys on to the window in front
    /// alone. There is nothing its user could allow.
    InFrontForGood,
    /// Nobody, for as long as this client runs.
    Nobody(Unread),
}

/// Why nobody reads the keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unread {
    /// The client has no way to read keys on this system: a phone, or a
    /// desktop on Linux without an X server. It counts before the other
    /// reason.
    NotOnThisSystem,
    /// The client was started with `--no-hotkeys`, or something drives it
    /// (`--mcp`), which leaves the keys alone in the same way.
    OffForThisRun,
}

impl Unread {
    /// What the Hotkeys page says in the place of the shortcuts.
    pub(crate) fn page_text(self) -> &'static str {
        match self {
            Self::NotOnThisSystem => msg::hotkeys_not_on_system(),
            Self::OffForThisRun => msg::hotkeys_off(),
        }
    }

    /// The line of the input mode that waits for a key.
    pub(crate) fn push_to_talk_hint(self) -> &'static str {
        match self {
            Self::NotOnThisSystem => msg::voice_push_to_talk_not_on_system(),
            Self::OffForThisRun => msg::voice_push_to_talk_off(),
        }
    }
}

impl Hotkeys {
    /// Why nobody reads the keys, where nobody does.
    pub const fn unread(&self) -> Option<Unread> {
        match self.reader {
            KeyReader::Nobody(why) => Some(why),
            KeyReader::Everywhere | KeyReader::InFront | KeyReader::InFrontForGood => None,
        }
    }

    /// Whether the shortcuts work only while the window is in front, until
    /// the user allows more.
    pub fn held_back(&self) -> bool {
        self.reader == KeyReader::InFront
    }

    /// The system lets the shortcuts work only while the window is in front,
    /// or everywhere again. What is known for the whole run it does not change.
    pub fn set_held_back(&mut self, held_back: bool) {
        if matches!(self.reader, KeyReader::Everywhere | KeyReader::InFront) {
            self.reader = if held_back {
                KeyReader::InFront
            } else {
                KeyReader::Everywhere
            };
        }
    }

    /// What is said to a user whose microphone never opens
    /// ([`Self::never_talks`]).
    pub(crate) fn no_talk_text(&self) -> &'static str {
        match self.unread() {
            None => msg::voice_no_talk_key(),
            Some(Unread::NotOnThisSystem) => msg::voice_no_talk_not_on_system(),
            Some(Unread::OffForThisRun) => msg::voice_no_talk_off(),
        }
    }

    /// What is said under the choice of the input mode while `mode` is chosen:
    /// that the microphone never opens, or that it will not in other programs.
    pub(crate) fn talk_notice(&self, mode: InputMode) -> Option<&'static str> {
        let only_in_front = self.reader == KeyReader::InFrontForGood;
        if self.never_talks(mode) {
            Some(if only_in_front {
                msg::voice_no_key_in_front()
            } else {
                self.no_talk_text()
            })
        } else if only_in_front && mode == InputMode::PushToTalk {
            Some(msg::voice_key_in_front())
        } else {
            None
        }
    }

    /// Whether a key is what push to talk lacks. Where it would be heard in
    /// front only, the other mode is the better way out.
    pub(crate) fn wants_a_key(&self) -> bool {
        matches!(self.reader, KeyReader::Everywhere | KeyReader::InFront)
    }
}

#[cfg(test)]
mod tests {
    use lurq::{app::events::KeyboardEvent, core::NodeId};

    use super::*;
    use crate::model::{HotkeyAction, InputMode, KeyChord, KeyName};

    const REASONS: [Unread; 2] = [Unread::NotOnThisSystem, Unread::OffForThisRun];

    /// Shortcuts of an earlier run, which `reader` reads now.
    fn kept(reader: KeyReader) -> Hotkeys {
        let mut hotkeys = Hotkeys {
            reader,
            ..Hotkeys::none()
        };
        for (action, key) in [
            (HotkeyAction::PushToTalk, KeyName::Space),
            (HotkeyAction::ToggleMute, KeyName::Mouse(4)),
            (HotkeyAction::PushToMute, KeyName::Mouse(5)),
        ] {
            hotkeys.set(action, Some(KeyChord::new([key])));
        }
        hotkeys
    }

    #[test]
    fn a_shortcut_nobody_reads_is_not_in_force_and_is_kept() {
        const NONE: [bool; 4] = [false; 4];
        let space =
            KeyboardEvent::new(" ", "Space", false, false, false, false, NodeId::UNASSIGNED);
        let (talk, activity) = (InputMode::PushToTalk, InputMode::VoiceActivity);
        for reader in [
            KeyReader::Everywhere,
            KeyReader::InFront,
            KeyReader::InFrontForGood,
        ] {
            let read = kept(reader);
            assert!(read.any_in_force(talk) && read.any_in_force(activity));
            assert!(read.claim(&space, Some(talk)));
            assert!(read.claims_button(4, NONE, talk) && read.claims_button(5, NONE, activity));
            assert!(!read.never_talks(talk));
        }
        for why in REASONS {
            let unread = kept(KeyReader::Nobody(why));
            for mode in InputMode::ALL {
                assert!(!unread.any_in_force(mode), "{why:?}");
                assert!(!unread.claim(&space, Some(mode)), "{why:?}");
                assert!(!unread.claims_button(4, NONE, mode), "{why:?}");
                assert!(!unread.claims_button(5, NONE, mode), "{why:?}");
            }
            // The key that is set opens no microphone.
            assert!(unread.never_talks(talk) && !unread.never_talks(activity));
            assert_eq!(unread.shortcuts, kept(KeyReader::Everywhere).shortcuts);
        }
    }

    #[test]
    fn nothing_that_happens_in_a_run_gives_the_keys_a_reader() {
        for why in REASONS {
            let mut hotkeys = kept(KeyReader::Nobody(why));
            for held_back in [true, false] {
                hotkeys.set_held_back(held_back);
                assert_eq!((hotkeys.unread(), hotkeys.held_back()), (Some(why), false));
            }
            hotkeys.clear();
            assert_eq!(hotkeys.unread(), Some(why));
        }
    }

    #[test]
    fn a_desktop_that_keeps_the_keys_to_the_window_in_front_does_so_for_the_run() {
        let mut hotkeys = kept(KeyReader::InFrontForGood);
        for held_back in [true, false] {
            hotkeys.set_held_back(held_back);
            assert_eq!(hotkeys.reader, KeyReader::InFrontForGood);
            assert!(!hotkeys.held_back(), "there is nothing to allow");
        }
        hotkeys.clear();
        assert_eq!(hotkeys.reader, KeyReader::InFrontForGood);
    }

    #[test]
    fn what_is_said_of_push_to_talk_goes_by_the_reader_and_the_key() {
        let (talk, activity) = (InputMode::PushToTalk, InputMode::VoiceActivity);
        let front = msg::voice_key_in_front();
        // The reader, what is said with a key, and what without one.
        for (reader, with, without) in [
            (KeyReader::Everywhere, None, msg::voice_no_talk_key()),
            (KeyReader::InFront, None, msg::voice_no_talk_key()),
            (
                KeyReader::InFrontForGood,
                Some(front),
                msg::voice_no_key_in_front(),
            ),
            (
                KeyReader::Nobody(Unread::OffForThisRun),
                Some(msg::voice_no_talk_off()),
                msg::voice_no_talk_off(),
            ),
        ] {
            let mut hotkeys = kept(reader);
            assert_eq!(hotkeys.talk_notice(talk), with, "{reader:?}");
            assert_eq!(hotkeys.talk_notice(activity), None, "{reader:?}");
            hotkeys.set(HotkeyAction::PushToTalk, None);
            assert!(hotkeys.never_talks(talk), "{reader:?}");
            assert_eq!(hotkeys.talk_notice(talk), Some(without), "{reader:?}");
            assert_eq!(hotkeys.talk_notice(activity), None, "{reader:?}");
        }
        // In front the key opens the microphone, so the voice block is silent;
        // without one it says no more than elsewhere.
        assert!(!kept(KeyReader::InFrontForGood).never_talks(talk));
        let none = Hotkeys {
            reader: KeyReader::InFrontForGood,
            ..Hotkeys::none()
        };
        assert_eq!(none.no_talk_text(), msg::voice_no_talk_key());
    }
}
