//! A hardware key that a party lacks: what its row on the Keys page says,
//! and the card of the left panel that asks for one touch of it
//! (`docs/design/specs/hardware-key-touch.md`).
//!
//! Which key that is and for which parties is decided by
//! `parties_core::key_touch`. Here are the words for it.

use super::KeyAsker;
use crate::l10n::{list, row};
use crate::msg;

/// How many parties a sentence of the window names before it counts.
const NAMED_IN_A_SENTENCE: usize = 2;
/// The same for a tooltip.
const NAMED_IN_A_TOOLTIP: usize = 4;

/// How far the touch of a key is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TouchPhase {
    /// It can be asked for.
    Ready,
    /// Not now: another key is asked for, or this one is being removed.
    Waits,
    /// It is being asked for, by whom.
    Asked(KeyAsker),
    /// The key was touched, and the parties are asked to take it.
    Answered(KeyAsker),
}

/// The touch of a key, as the card and the row of the key show it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyTouch {
    pub phase: TouchPhase,
    /// The last try came to nothing.
    pub failed: bool,
}

impl KeyTouch {
    /// A touch nobody asked for yet.
    pub const READY: Self = Self {
        phase: TouchPhase::Ready,
        failed: false,
    };

    /// Whether the key is asked for, or its parties are.
    pub const fn is_under_way(self) -> bool {
        matches!(self.phase, TouchPhase::Asked(_) | TouchPhase::Answered(_))
    }

    /// "Link key", or "Try again" after a try that came to nothing.
    pub fn link_label(self) -> &'static str {
        if self.failed {
            msg::common_try_again()
        } else {
            msg::key_touch_link()
        }
    }

    /// What is waited for.
    fn waits_for(self) -> Option<&'static str> {
        match self.phase {
            TouchPhase::Ready | TouchPhase::Waits => None,
            TouchPhase::Asked(asker) | TouchPhase::Answered(asker) => Some(match asker {
                KeyAsker::System => msg::key_touch_windows_asks(),
                KeyAsker::Window => msg::key_touch_waiting(),
            }),
        }
    }
}

/// The parties that lack a hardware key, by name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissingKey {
    /// Those one touch links it to.
    pub connected: Vec<String>,
    pub offline: Vec<String>,
    pub touch: KeyTouch,
}

impl MissingKey {
    /// What the row of the key says of it.
    pub fn line(&self) -> String {
        if let Some(waits) = self.touch.waits_for() {
            return waits.to_owned();
        }
        if self.connected.is_empty() {
            return msg::key_missing_offline(&in_a_sentence(&self.offline));
        }
        let parties = in_a_sentence(&[&self.connected[..], &self.offline].concat());
        if self.touch.failed {
            msg::key_missing_failed(&parties)
        } else {
            msg::key_missing(&parties)
        }
    }

    /// Whether the row has a button for it: there is a party to link the
    /// key to, or a request to end.
    pub fn has_button(&self) -> bool {
        self.touch.is_under_way() || !self.connected.is_empty()
    }
}

/// The card that asks for the touch of a key a party lacks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyRequest {
    pub key: u32,
    /// The name of the key.
    pub name: String,
    /// The party in view.
    pub party: String,
    /// The others the same touch links the key to.
    pub more: Vec<String>,
    /// The identity has more than one hardware key: the card says which.
    pub several_keys: bool,
    pub touch: KeyTouch,
}

/// The line under the title of the card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeyRequestLine {
    /// "and 2 more parties".
    Parties(String),
    /// The name of the key, which ends in an ellipsis where it is long, and
    /// what stands after it whatever its length: "· 2 more parties".
    Key { name: String, more: Option<String> },
    /// What to do after a try that came to nothing.
    Advice(String),
}

impl KeyRequest {
    pub fn title(&self) -> String {
        match self.touch.waits_for() {
            Some(waits) => waits.to_owned(),
            None if self.touch.failed => msg::key_touch_failed(&self.party),
            None => msg::key_touch_title(&self.party),
        }
    }

    /// The second line, where there is anything to say. It stays as it is
    /// while the key is asked for, and the card as high.
    pub fn line(&self) -> Option<KeyRequestLine> {
        if self.touch.failed {
            let advice = msg::key_touch_failed_line(&self.name);
            return Some(KeyRequestLine::Advice(advice));
        }
        let more = u64::try_from(self.more.len()).unwrap_or(u64::MAX);
        match (self.several_keys, more) {
            (false, 0) => None,
            (false, more) => Some(KeyRequestLine::Parties(msg::key_touch_more(more))),
            (true, more) => Some(KeyRequestLine::Key {
                name: msg::key_touch_key(&self.name),
                more: (more > 0).then(|| msg::key_touch_key_more(more)),
            }),
        }
    }

    /// All of it, whatever the card has room for.
    pub fn whole(&self) -> String {
        let parties: Vec<_> = core::iter::once(&self.party)
            .chain(&self.more)
            .cloned()
            .collect();
        let parties = in_a_tooltip(&parties);
        if self.touch.failed {
            msg::key_touch_failed_whole(&self.name, &parties)
        } else {
            msg::key_touch_whole(&self.name, &parties)
        }
    }
}

/// "Night Shift", "Night Shift and Raiders", "Night Shift and 2 more".
pub(crate) fn in_a_sentence(parties: &[String]) -> String {
    if parties.len() <= NAMED_IN_A_SENTENCE {
        list(parties)
    } else {
        first_and_more(parties, 1)
    }
}

/// The same with up to four names.
fn in_a_tooltip(parties: &[String]) -> String {
    if parties.len() <= NAMED_IN_A_TOOLTIP {
        list(parties)
    } else {
        first_and_more(parties, NAMED_IN_A_TOOLTIP)
    }
}

fn first_and_more(parties: &[String], named: usize) -> String {
    let (first, more) = parties.split_at(named);
    let more = u64::try_from(more.len()).unwrap_or(u64::MAX);
    msg::key_touch_parties_more(&row(first), more)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PARTIES: [&str; 6] = [
        "Night Shift",
        "Raiders",
        "Attic",
        "Old Guild",
        "Den",
        "Loft",
    ];

    fn names(count: usize) -> Vec<String> {
        PARTIES[..count]
            .iter()
            .map(|name| (*name).to_owned())
            .collect()
    }

    fn request(parties: usize, several_keys: bool, failed: bool) -> KeyRequest {
        let mut names = names(parties);
        KeyRequest {
            key: 2,
            name: "YubiKey desk".to_owned(),
            party: names.remove(0),
            more: names,
            several_keys,
            touch: KeyTouch {
                failed,
                ..KeyTouch::READY
            },
        }
    }

    #[test]
    fn the_card_says_what_there_is_to_say_and_no_more() {
        let line = |parties, several, failed| request(parties, several, failed).line();
        assert_eq!(line(1, false, false), None);
        let parties = |text: &str| Some(KeyRequestLine::Parties(text.to_owned()));
        assert_eq!(line(2, false, false), parties("and 1 more party"));
        assert_eq!(line(3, false, false), parties("and 2 more parties"));
        let key = |more: Option<&str>| {
            Some(KeyRequestLine::Key {
                name: "\u{201c}YubiKey desk\u{201d}".to_owned(),
                more: more.map(str::to_owned),
            })
        };
        assert_eq!(line(1, true, false), key(None));
        assert_eq!(line(2, true, false), key(Some("\u{b7} 1 more party")));
        // The advice takes the place of all of it.
        let advice = "Plug in and touch \u{201c}YubiKey desk\u{201d}.".to_owned();
        assert_eq!(line(3, true, true), Some(KeyRequestLine::Advice(advice)));
    }

    #[test]
    fn the_second_line_stays_while_the_key_is_asked_for() {
        for failed in [false, true] {
            let mut request = request(3, true, failed);
            let before = request.line();
            for asker in [KeyAsker::System, KeyAsker::Window] {
                for phase in [TouchPhase::Asked(asker), TouchPhase::Answered(asker)] {
                    request.touch.phase = phase;
                    assert_eq!(request.line(), before);
                    let title = match asker {
                        KeyAsker::System => "Windows is asking for your key",
                        KeyAsker::Window => "Waiting for your key",
                    };
                    assert_eq!(request.title(), title);
                }
            }
        }
    }

    #[test]
    fn a_tooltip_names_up_to_four_parties() {
        let whole = |parties| request(parties, false, false).whole();
        assert_eq!(whole(1), "Link \u{201c}YubiKey desk\u{201d} to Night Shift");
        let four = "Link \u{201c}YubiKey desk\u{201d} to Night Shift, Raiders, Attic and Old Guild";
        assert_eq!(whole(4), four);
        let six = "Link \u{201c}YubiKey desk\u{201d} to \
                   Night Shift, Raiders, Attic, Old Guild and 2 more";
        assert_eq!(whole(6), six);
        assert_eq!(
            request(2, false, true).whole(),
            "\u{201c}YubiKey desk\u{201d} is not linked to Night Shift and Raiders. \
             Plug it in and touch it."
        );
    }

    #[test]
    fn a_row_names_the_connected_parties_first() {
        let missing = |connected, offline, failed| MissingKey {
            connected: names(3)[..connected].to_vec(),
            offline: names(3)[connected..connected + offline].to_vec(),
            touch: KeyTouch {
                failed,
                ..KeyTouch::READY
            },
        };
        let yet =
            |parties: &str| format!("Not linked to {parties} yet. One touch of the key links it.");
        assert_eq!(missing(1, 0, false).line(), yet("Night Shift"));
        assert_eq!(missing(1, 1, false).line(), yet("Night Shift and Raiders"));
        assert_eq!(missing(1, 2, false).line(), yet("Night Shift and 2 more"));
        assert_eq!(
            missing(1, 0, true).line(),
            "Not linked to Night Shift. Plug in this key and touch it."
        );
        // Nothing can be done now, whatever became of the last try.
        for failed in [false, true] {
            let offline = missing(0, 1, failed);
            assert_eq!(
                offline.line(),
                "Not linked to Night Shift yet. It can be linked while you are connected there."
            );
            assert!(!offline.has_button());
        }
    }
}
