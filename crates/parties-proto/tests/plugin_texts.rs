//! What somebody reads of a text of a plugin.

use std::borrow::Cow;

use parties_proto::plugins::{Lines, readable};

fn both(text: &str) -> [Cow<'_, str>; 2] {
    [Lines::Many, Lines::One].map(|lines| readable(text, lines))
}

/// England, Scotland and Wales, whose flags are made of tags.
const FLAGS: [&str; 3] = [
    "\u{1F3F4}\u{E0067}\u{E0062}\u{E0065}\u{E006E}\u{E0067}\u{E007F}",
    "\u{1F3F4}\u{E0067}\u{E0062}\u{E0073}\u{E0063}\u{E0074}\u{E007F}",
    "\u{1F3F4}\u{E0067}\u{E0062}\u{E0077}\u{E006C}\u{E0073}\u{E007F}",
];

#[test]
fn what_people_write_stays_as_it_is() {
    let texts = [
        "",
        "  two  spaces ",
        // Marks of a direction, in Hebrew and beside it.
        "שלום\u{200F}!",
        "(\u{200E}2\u{200E})",
        "\u{061C}١٢",
        // Between words of Khmer, a joiner of Persian and one of a family.
        "ខ្ញុំ\u{200B}ស្រឡាញ់",
        "می\u{200C}خواهم",
        "👨\u{200D}👩\u{200D}👧",
        "Donau\u{AD}dampf\u{AD}schiff",
        // Mongolian, two signs of Arabic, an empty cell of Braille.
        "\u{1820}\u{180E}\u{1820}",
        "\u{0601}\u{06DD}",
        "\u{2801}\u{2800}\u{2801}",
        // Only in front does it say something else.
        "a\u{FEFF}b",
        "\u{2060}\u{206A}\u{2065}\u{202F}\u{A0}",
    ];
    for text in texts.into_iter().chain(FLAGS) {
        for read in both(text) {
            assert!(
                matches!(read, Cow::Borrowed(read) if read == text),
                "{text:?}"
            );
        }
    }
}

#[test]
fn what_would_break_its_place_is_taken_out() {
    for (text, lines, line) in [
        ("a\nb", "a\nb", "a b"),
        ("a\r\nb", "a\nb", "a b"),
        ("a\rb", "a\nb", "a b"),
        ("a\r\r\n\nb", "a\n\n\nb", "a   b"),
        ("a\r", "a\n", "a "),
        ("a\u{2028}b\u{2029}c", "a\nb\nc", "a b c"),
        ("a\tb", "a b", "a b"),
        ("\u{FEFF}Slow elevator", "Slow elevator", "Slow elevator"),
        ("\u{FEFF}\0\u{FEFF}a", "a", "a"),
        (
            "a\t\u{FEFF}\u{200F}b",
            "a \u{FEFF}\u{200F}b",
            "a \u{FEFF}\u{200F}b",
        ),
        ("gnp.\u{202E}exe", "gnp.exe", "gnp.exe"),
        ("\0\u{202A}\u{FEFF}\u{2069}", "", ""),
    ] {
        assert_eq!(both(text), [lines, line], "{text:?}");
    }
}

/// Of every character there is, alone between two others.
#[test]
fn these_ranges_and_no_others_are_touched() {
    let replaced = |character| matches!(character, '\t' | '\n' | '\r' | '\u{2028}' | '\u{2029}');
    for character in '\0'..=char::MAX {
        let text = format!("a{character}b");
        let expected = match u32::from(character) {
            _ if replaced(character) => "a b",
            0..=0x1F | 0x7F..=0x9F | 0x202A..=0x202E | 0x2066..=0x2069 => "ab",
            _ => &text,
        };
        let code = u32::from(character);
        assert_eq!(readable(&text, Lines::One), expected, "U+{code:04X}");
    }
}

#[test]
fn what_was_read_is_read_again_as_it_is_and_never_longer() {
    let parts = [
        "\u{FEFF}", "\r", "\n", "\t", "\0", "\u{202E}", "\u{2028}", "a",
    ];
    for count in 0..parts.len().pow(4) {
        let digit = |place: u32| parts[count / parts.len().pow(place) % parts.len()];
        let text = [digit(0), digit(1), digit(2), digit(3)].concat();
        for lines in [Lines::Many, Lines::One] {
            let read = readable(&text, lines);
            assert!(read.len() <= text.len(), "{text:?}");
            assert_eq!(readable(&read, lines), read, "{text:?}");
        }
    }
}
