//! The colours of the poker, and the sizes several parts of the page share
//! (docs/design/specs/plugins.md, "Tokens of poker").

use parties_plugin::MemberId;
use parties_plugin::client::Node;
use parties_plugin::client::build::{Color, rgb, rgba, text};
use parties_plugin::text::{Text, message};

use super::Act;

/// What the page is made of.
pub type Thing = Node<Act>;

/// How much is seen of somebody who folded or is away.
pub const AWAY: f32 = 0.28;
/// How high a button is that one presses in a hurry.
pub const BUTTON: f32 = 48.0;

/// What lies on what in the scene. What one can press is above all else, so
/// that no card on its way lies over it.
pub mod above {
    pub const CLOTH: i16 = 0;
    pub const SEAT: i16 = 1;
    pub const PALE_CARD: i16 = 2;
    pub const CARD: i16 = 3;
    pub const CHIPS: i16 = 5;
    pub const WORDS: i16 = 6;
    pub const TO_PRESS: i16 = 7;
}

macro_rules! colors {
    ($($(#[$doc:meta])* $name:ident: $color:expr;)*) => {
        $($(#[$doc])* pub fn $name() -> Color { $color })*
    };
}

colors! {
    /// The ground of the page.
    room: rgb(0x14, 0x1A, 0x18);
    ivory: rgb(0xF6, 0xF1, 0xE6);
    ivory_quiet: rgb(0xD9, 0xD2, 0xC3);
    plate: rgba(0x0E, 0x14, 0x11, 0xD9);
    /// The plate of what lies over the table: nothing shines through.
    panel: rgb(0x0E, 0x14, 0x11);
    plate_line: rgba(0xFF, 0xFF, 0xFF, 0x21);
    slot: rgba(0, 0, 0, 0x2E);
    slot_line: rgba(0xFF, 0xFF, 0xFF, 0x33);
    /// Whose turn it is, the time, and what won.
    turn: rgb(0xFF, 0xC5, 0x34);
    won: rgb(0x8F, 0xE3, 0xB6);
    lost: rgb(0xFF, 0xA9, 0xA0);
    /// Figures on ivory.
    ink: rgb(0x1E, 0x23, 0x28);
    /// Over a card that does not count: the ground of the page, so much that one
    /// sees at a glance which do, and the card can still be read.
    veil: rgba(0x14, 0x1A, 0x18, 0x94);
}

/// The name of a member, as the client writes it.
pub fn who(member: MemberId) -> Text {
    message("who").member("who", member).into()
}

/// What only those are told who do not see the page. It is read out when it
/// changes.
pub fn heard(key: &str, words: Option<Text>) -> Thing {
    let words = words.unwrap_or_else(|| "".into());
    text(words)
        .said()
        .key(format!("heard {key}"))
        .width(0.0)
        .height(0.0)
        .opacity(0.0)
        .into()
}
