//! The rules a text is set by, one by one, and what they must keep: every
//! letter of every text.

use super::{Inset, LINE, LONGEST, LicenceBlock as Block, LicenceText, is_drawn};

/// The licences that are in the repository, as their files have them.
const TEXTS: [&str; 9] = [
    include_str!("../../../../../LICENSE"),
    include_str!("../../../../parties-audio/model/deepfilternet3/LICENSE-APACHE"),
    include_str!("../../../../parties-audio/model/deepfilternet3/LICENSE-MIT"),
    include_str!("../../../../parties-amf/LICENSE-AMD"),
    include_str!("../../../../parties-nvcodec/LICENSE-NVIDIA"),
    include_str!("../../../fonts/Inter-OFL.txt"),
    include_str!("../../../fonts/GeistMono-OFL.txt"),
    include_str!("../../../../../vendor/cosmic-text/LICENSE-APACHE"),
    include_str!("../../../../../vendor/swash/LICENSE-MIT"),
];

fn set(text: &str) -> Vec<Block> {
    LicenceText::of(text).blocks
}

fn plain(words: &str) -> Block {
    moved(Inset::None, words)
}

fn moved(inset: Inset, words: &str) -> Block {
    let words = words.to_owned().into();
    Block::Paragraph { inset, words }
}

fn title(lines: &[&str]) -> Block {
    Block::Title(lines.iter().map(|&line| line.to_owned().into()).collect())
}

/// The letters of `text`, without its spaces and the lines that were drawn.
fn letters(text: &str) -> String {
    let lines = text.split(['\n', '\r', '\u{c}']);
    let lines = lines.filter(|line| !is_drawn(&line.replace(char::is_whitespace, " ")));
    lines
        .flat_map(str::chars)
        .filter(|letter| !letter.is_whitespace())
        .collect()
}

fn set_letters(text: &str) -> String {
    let words = |block| match block {
        Block::Title(lines) => lines.into_iter().map(|line| line.words).collect(),
        Block::Rule => String::new(),
        Block::Paragraph { words, .. } => words.words,
    };
    let words = set(text).into_iter().map(words).collect::<String>();
    words
        .chars()
        .filter(|letter| !letter.is_whitespace())
        .collect()
}

#[test]
fn lines_of_a_sentence_are_one_paragraph_and_an_empty_line_ends_it() {
    let text = "Permission is hereby granted, free of\r\ncharge, to any person obtaining a \
                copy\n \t \nof this software.   \n";
    assert_eq!(
        set(text),
        [
            plain("Permission is hereby granted, free of charge, to any person obtaining a copy"),
            plain("of this software."),
        ]
    );
    assert_eq!(set("one\u{c}two"), [plain("one"), plain("two")]);
    assert_eq!(set(""), []);
    assert_eq!(set(" \r\n\t\r\n"), []);
}

#[test]
fn a_word_divided_at_its_hyphen_is_whole_again() {
    let divided = "it is a royalty-\nfree licence of a kind\n";
    assert_eq!(
        set(divided),
        [plain("it is a royalty-free licence of a kind")]
    );
    // A sign that stands alone divides nothing.
    let dash = "there is a dash here -\nand more after it that is long";
    let whole = "there is a dash here - and more after it that is long";
    assert_eq!(set(dash), [plain(whole)]);
}

#[test]
fn a_line_drawn_with_signs_is_a_line() {
    for drawn in [
        "---",
        "  ===========  ",
        "* * *",
        "/* ---- */",
        "~~~~",
        "+--+",
        "__#",
    ] {
        let text = format!("one line\n{drawn}\nanother line");
        let lines = [plain("one line"), Block::Rule, plain("another line")];
        assert_eq!(set(&text), lines, "{drawn}");
    }
    for words in ["--", "--- a", "..."] {
        assert!(!set(words).contains(&Block::Rule), "{words}");
    }
}

#[test]
fn lines_in_the_middle_are_a_title_that_keeps_them() {
    let text = "                                 Apache   License\n\
                \t\t           Version 2.0, January 2004\n\n   1. Definitions.";
    let lines = title(&["Apache License", "Version 2.0, January 2004"]);
    // The indent of a title says nothing of the others.
    assert_eq!(set(text), [lines, plain("1. Definitions.")]);
    let one_outside = "                    Far in\n               less";
    assert!(!matches!(set(one_outside)[0], Block::Title(_)));
}

#[test]
fn what_begins_with_a_mark_is_a_paragraph_of_its_own() {
    let before = "a line that is as long as the others are here";
    for mark in [
        "Copyright 2020 somebody and somebody else, too",
        "\u{a9} 2020 somebody and somebody else, and others",
        "All rights reserved, by everybody who is named here",
        "- a point of a list with as many words as it has",
        "* a point of a list with as many words as it has",
        "\u{2022} a point of a list with as many words",
        "1. a point of a list with as many words as it has",
        "2.1. a point of a list with as many words as it",
        "a) a point of a list with as many words as it has",
        "(c) a point of a list with as many words as it has",
        "(viii) a point of a list with as many words as it",
    ] {
        let paragraphs = set(&format!("{before}\n{mark}"));
        assert_eq!(paragraphs, [plain(before), plain(mark)]);
    }
    for no_mark in [
        "-point without a space after it, so it is a word",
        "etc. is no point of a list, and goes on as it is",
        "(either) of them is too long to be the number of",
        "() of nothing",
        "1.5 is a number, and begins no point of any list",
    ] {
        let whole = format!("{before} {no_mark}");
        assert_eq!(set(&format!("{before}\n{no_mark}")), [plain(&whole)]);
    }
}

#[test]
fn a_line_that_was_ended_on_purpose_stays_ended() {
    // The longest has 30 letters, the first 19 and then 20.
    let long = "abcdefghij abcdefghij abcdefgh";
    let short = "abcdefghij abcdefgh";
    assert_eq!(
        set(&format!("{short}\n{long}")),
        [plain(short), plain(long)]
    );
    let enough = "abcdefghij abcdefghi";
    let whole = format!("{enough} {long}");
    assert_eq!(set(&format!("{enough}\n{long}")), [plain(&whole)]);
}

#[test]
fn a_table_keeps_its_lines() {
    let table = "name of the one    who made it\nthe other     somebody else who is\nand on";
    assert_eq!(
        set(table),
        [
            plain("name of the one who made it"),
            plain("the other somebody else who is"),
            plain("and on"),
        ]
    );
}

#[test]
fn a_paragraph_is_moved_in_by_how_far_it_was() {
    let text = "  first\n\n    second, whose lines\n      are not alike\n\n         third";
    assert_eq!(
        set(text),
        [
            plain("first"),
            moved(Inset::Little, "second, whose lines are not alike"),
            moved(Inset::Much, "third"),
        ]
    );
    // A tab goes to the next column of eight, wherever it stands.
    let tab = "none\n\n    \tnear";
    assert_eq!(set(tab), [plain("none"), moved(Inset::Much, "near")]);
}

#[test]
fn no_paragraph_is_too_long_for_a_row() {
    let words = "seven77 ".repeat(2000);
    let endless = "x".repeat(2 * LONGEST + 1);
    let middle = format!("{}{endless}", " ".repeat(20));
    // Each line of a title is one of the row, however short it is.
    let narrow = format!("{}x\n", " ".repeat(20)).repeat(2 * LONGEST / LINE + 1);
    for text in [&words, &endless, &middle, &narrow] {
        let pieces = set(text);
        assert!(pieces.len() >= 3, "{}", pieces.len());
        for piece in pieces {
            let length = match piece {
                Block::Title(lines) => {
                    assert!(lines.len() <= LONGEST / LINE, "{}", lines.len());
                    lines.iter().map(|line| line.count).sum()
                }
                Block::Paragraph { words, .. } => {
                    // Cut at a space, where there is one.
                    let whole =
                        words.words.starts_with("seven77") && words.words.ends_with("seven77");
                    assert!(whole || words.words.starts_with('x'));
                    words.count
                }
                Block::Rule => 0,
            };
            assert!((1..=LONGEST).contains(&length), "{length}");
        }
        assert_eq!(set_letters(text), letters(text));
    }
}

#[test]
fn a_licence_of_the_repository_loses_no_letter() {
    for text in TEXTS {
        assert_eq!(set_letters(text), letters(text));
    }
    let apache = set(TEXTS[1]);
    let lines = [
        "Apache License",
        "Version 2.0, January 2004",
        "http://www.apache.org/licenses/",
    ];
    assert_eq!(apache[0], title(&lines));
    assert_eq!(apache[2], plain("1. Definitions."));
    let mit = set(TEXTS[0]);
    let [Block::Paragraph { words, .. }, ..] = &mit[2..] else {
        panic!("{:?}", mit[2]);
    };
    let words = &words.words;
    assert!(words.starts_with("Permission is hereby granted"));
    assert!(words.ends_with("subject to the following conditions:"));
}

#[test]
fn words_know_how_wide_they_are_about() {
    let known = |words: &str| {
        let set = super::SetWords::from(words.to_owned());
        (set.count, set.in_capitals)
    };
    assert_eq!(known("Two words"), (9, false));
    assert_eq!(known("AS is, for 1"), (12, false));
    assert_eq!(known("AS IS, or 1"), (11, true));
    assert_eq!(known("\u{c4}\u{d6} 12-34"), (8, true));
    assert_eq!(known("12-34"), (5, false));
}

#[test]
fn a_text_without_words_says_nothing() {
    for text in ["", " \n\t\n\n", "----\n\n*****"] {
        assert!(!LicenceText::of(text).has_words(), "{text:?}");
    }
    for text in ["a", "----\n.", "                    a"] {
        assert!(LicenceText::of(text).has_words(), "{text:?}");
    }
}

/// Texts nobody wrote, made of what the rules look at.
#[test]
fn no_text_loses_a_letter() {
    const PIECES: [&str; 24] = [
        "\n",
        "\n",
        "\n\n",
        "\r\n",
        "\r",
        "\t",
        "\u{c}",
        " ",
        "   ",
        "                 ",
        "-",
        "---",
        "=",
        "*",
        "(c)",
        "(",
        ")",
        "1.",
        "a",
        "word",
        "Copyright",
        "\u{a9}",
        "\u{65e5}\u{672c}",
        "\u{a0}",
    ];
    let mut seed = 1_u64;
    let mut next = |most: usize| {
        // xorshift: the same texts in every run.
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        usize::try_from(seed % most as u64).unwrap()
    };
    for _ in 0..4000 {
        let count = next(60);
        let text: String = (0..count).map(|_| PIECES[next(PIECES.len())]).collect();
        assert_eq!(set_letters(&text), letters(&text), "{text:?}");
    }
}
