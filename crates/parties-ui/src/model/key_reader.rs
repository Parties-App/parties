//! Who reads the keys of the shortcuts: without anybody the pages say so
//! instead of offering what would do nothing.

use super::Hotkeys;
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
    /// Nobody, for as long as this client runs.
    Nobody(Unread),
}

/// Why nobody reads the keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unread {
    /// The client has no code that reads keys on this system. It counts
    /// before the other reason.
    NotOnThisSystem,
    /// The client was started with `--no-hotkeys`, or something drives it
    /// (`--mcp`), which leaves the keys alone in the same way.
    OffForThisRun,
}

impl Unread {
    /// What the Hotkeys page says in the place of the shortcuts.
    pub(crate) fn page_text(self) -> &'static str {
        match self {
            Self::NotOnThisSystem => msg::hotkeys_not_on_linux(),
            Self::OffForThisRun => msg::hotkeys_off(),
        }
    }

    /// The line of the input mode that waits for a key.
    pub(crate) fn push_to_talk_hint(self) -> &'static str {
        match self {
            Self::NotOnThisSystem => msg::voice_push_to_talk_not_on_linux(),
            Self::OffForThisRun => msg::voice_push_to_talk_off(),
        }
    }
}

impl Hotkeys {
    /// Why nobody reads the keys, where nobody does.
    pub const fn unread(&self) -> Option<Unread> {
        match self.reader {
            KeyReader::Nobody(why) => Some(why),
            KeyReader::Everywhere | KeyReader::InFront => None,
        }
    }

    /// Whether the shortcuts work only while the window is in front.
    pub fn held_back(&self) -> bool {
        self.reader == KeyReader::InFront
    }

    /// The system lets the shortcuts work only while the window is in front,
    /// or everywhere again. Where nobody reads the keys it changes nothing.
    pub fn set_held_back(&mut self, held_back: bool) {
        if self.unread().is_none() {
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
            Some(Unread::NotOnThisSystem) => msg::voice_no_talk_not_on_linux(),
            Some(Unread::OffForThisRun) => msg::voice_no_talk_off(),
        }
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
        for reader in [KeyReader::Everywhere, KeyReader::InFront] {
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
}
