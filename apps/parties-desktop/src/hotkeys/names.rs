//! The codes of the keys, and what the Hotkeys page calls them.
//!
//! A [`Key::Code`] is the code of the system that captured it
//! (`parties_store::settings`), and all three desktops have the same: the
//! virtual-key codes of Windows. macOS and Linux have a table in
//! `crate::os` that says which of their keys has which.

use parties_store::settings::{Chord, Key, Modifiers};
use parties_ui::model::{KeyChord, KeyName};

use super::vk;

/// The name of a key, as the Hotkeys page shows it.
#[must_use]
pub fn key_name(key: Key) -> KeyName {
    let code = match key {
        Key::Mouse(1) => return KeyName::LeftClick,
        Key::Mouse(2) => return KeyName::RightClick,
        Key::Mouse(3) => return KeyName::MiddleClick,
        Key::Mouse(button) => return KeyName::Mouse(button),
        Key::Code(code) => code,
    };
    let sign = |code: u32| char::from_u32(code).unwrap_or_default();
    match code {
        0x08 => KeyName::Backspace,
        0x09 => KeyName::Tab,
        0x0D => KeyName::Enter,
        0x13 => KeyName::Pause,
        0x14 => KeyName::CapsLock,
        0x1B => KeyName::Escape,
        0x20 => KeyName::Space,
        0x21 => KeyName::PageUp,
        0x22 => KeyName::PageDown,
        0x23 => KeyName::End,
        0x24 => KeyName::Home,
        0x25 => KeyName::Left,
        0x26 => KeyName::Up,
        0x27 => KeyName::Right,
        0x28 => KeyName::Down,
        0x2C => KeyName::PrintScreen,
        0x2D => KeyName::Insert,
        0x2E => KeyName::Delete,
        0x6A => KeyName::Pad('*'),
        0x6B => KeyName::Pad('+'),
        0x6D => KeyName::Pad('-'),
        0x6E => KeyName::Pad('.'),
        0x6F => KeyName::Pad('/'),
        0x90 => KeyName::NumLock,
        0x91 => KeyName::ScrollLock,
        0xBA => KeyName::Printed(';'),
        0xBB => KeyName::Printed('='),
        0xBC => KeyName::Printed(','),
        0xBD => KeyName::Printed('-'),
        0xBE => KeyName::Printed('.'),
        0xBF => KeyName::Printed('/'),
        0xC0 => KeyName::Printed('`'),
        0xDB => KeyName::Printed('['),
        0xDC => KeyName::Printed('\\'),
        0xDD => KeyName::Printed(']'),
        0xDE => KeyName::Printed('\''),
        // Digits and letters have the code of their character.
        0x30..=0x39 | 0x41..=0x5A => KeyName::Printed(sign(code)),
        0x60..=0x69 => KeyName::Pad(sign(code - 0x60 + 0x30)),
        0x70..=0x87 => KeyName::Function(code - vk::F1 + 1),
        _ => KeyName::Code(code),
    }
}

/// A chord as the window has it, which shows it on the Hotkeys page.
#[must_use]
pub fn shown(chord: &Chord) -> KeyChord {
    let down = chord.modifiers();
    let modifiers = [
        (Modifiers::CTRL, KeyName::Ctrl),
        (Modifiers::SHIFT, KeyName::Shift),
        (Modifiers::ALT, KeyName::Alt),
        (Modifiers::META, KeyName::Meta),
    ]
    .into_iter()
    .filter(|(modifier, _)| down.contains(*modifier))
    .map(|(_, name)| name);
    KeyChord::new(modifiers.chain(chord.keys().iter().copied().map(key_name)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_have_names() {
        assert_eq!(key_name(Key::Code(0x41)).label(), "A");
        assert_eq!(key_name(Key::Code(0x39)).label(), "9");
        assert_eq!(key_name(Key::Code(0x70)).label(), "F1");
        assert_eq!(key_name(Key::Code(0x87)).label(), "F24");
        assert_eq!(key_name(Key::Code(0x20)).label(), "Space");
        assert_eq!(key_name(Key::Code(0x65)).label(), "Num 5");
        assert_eq!(key_name(Key::Code(0xE7)).label(), "Key 231");
        assert_eq!(key_name(Key::Mouse(3)).label(), "Middle click");
        assert_eq!(key_name(Key::Mouse(5)).label(), "Mouse 5");
        let modifiers = Modifiers::ALT.with(Modifiers::META);
        let keys = [Key::Code(0x47), Key::Mouse(4)];
        assert_eq!(
            shown(&Chord::new(modifiers, &keys).expect("a chord")).label(),
            if cfg!(target_os = "macos") {
                "Option + Cmd + G + Mouse 4"
            } else if cfg!(target_os = "linux") {
                "Alt + Super + G + Mouse 4"
            } else {
                "Alt + Win + G + Mouse 4"
            }
        );
    }
}
