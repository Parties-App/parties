//! No page of messages freezes the client, whatever is in them: a channel
//! full of the longest hostile messages opens about as fast as one full of
//! ordinary words.
//!
//! What was slow is in the toolkit's cosmic-text, of which this workspace
//! builds a corrected copy (`vendor/cosmic-text`, why: the root
//! `Cargo.toml`); that a text ends nothing either is in `hostile_texts.rs`.

mod common;

use std::{
    ops::RangeInclusive,
    time::{Duration, Instant},
};

use common::Harness;
use lurq::app::App;
use parties_proto::limits::{DEFAULT_MAX_MESSAGE_CHARS, HISTORY_PAGE};
use parties_ui::{
    fixtures::{self, Pictures},
    model::{ChatItem, Message, MessageId, ShellState},
    theme::{self, TextRole},
};

/// How many times as long as a page of ordinary words another page may take.
/// Without the corrections it was more than a hundred and fifty times. The
/// tests build optimised what lays a text out: there the slowest page, one of
/// rare ideographs, takes between three and four times as long, and on a
/// machine with every core busy none took eight.
const SLOWER_AT_MOST: u32 = 30;

/// How often the time of a page and that of a word is taken. A disturbance only
/// adds to a time, so the fastest is the honest one. What is compared takes
/// turns: a disturbance that lasts meets both.
const PAGE_TURNS: usize = 3;
const WORD_TURNS: usize = 8;

/// What a message repeats: characters that no font has, one cluster without
/// end, and clusters that join.
const REPEATED: [&str; 7] = [
    // A control and a code point of nobody.
    "\u{1}",
    "\u{10ffff}",
    // An accent, a joiner, a letter of the flag of a region.
    "\u{301}",
    "\u{200d}",
    "\u{e0067}",
    // People joined to one emoji, and consonants stacked on one another.
    "\u{1f468}\u{200d}",
    "\u{1780}\u{17d2}",
];

/// What makes one word without end that another font than that of the interface
/// draws: letters from right to left and from left to right, and the vowel AM
/// of Thai, which joins what is before it, itself too: alone, and that of Thai
/// and of Lao with a mark between.
const OTHER_FONTS: [&str; 5] = [
    "\u{645}",
    "\u{915}",
    "\u{e33}",
    "\u{e33}\u{e38}",
    "\u{eb3}\u{ebc}",
];

/// Where characters begin of which a message has each but once, and how many
/// there are: hieroglyphs, ideographs that only a rare font has, and code
/// points that Unicode has given to nothing.
const IN_TURN: [(u32, u32); 3] = [(0x1_3460, 3900), (0x2_0000, 42_000), (0xa_0000, 60_000)];

fn characters() -> usize {
    usize::try_from(DEFAULT_MAX_MESSAGE_CHARS).expect("a length")
}

fn messages() -> u32 {
    HISTORY_PAGE.default
}

/// The chat with a page of messages, each with the text `words` gives for
/// its place.
fn page_of(words: impl Fn(u32) -> String) -> ShellState {
    let mut state = fixtures::glass_shell(&Pictures::none());
    let first = state.chat.items.iter().find_map(|item| match item {
        ChatItem::Message(message) => Some(message.clone()),
        _ => None,
    });
    let first = first.expect("the chat has a message");
    let page = (0..messages()).map(|place| {
        ChatItem::Message(Box::new(Message {
            id: MessageId(1000 + u64::from(place)),
            text: words(place),
            ..*first.clone()
        }))
    });
    state.chat.items = page.collect();
    state
}

/// How long the window takes to open on such a page.
fn time(words: impl Fn(u32) -> String) -> Duration {
    let state = page_of(words);
    let begun = Instant::now();
    let mut shell = Harness::with(state);
    let took = begun.elapsed();
    for place in [0, messages() - 1] {
        let (.., width, height) = shell.bounds(&format!("message-text-{}", 1000 + place));
        assert!(width > 0.0 && height > 0.0, "message {place} is laid out");
    }
    took
}

fn ordinary(place: u32) -> String {
    let words = format!("Some words number {place}, as a person writes them. ");
    words.chars().cycle().take(characters()).collect()
}

/// A page of messages that repeat `piece`. Each has another length: what
/// was laid out before is not laid out again.
fn repeated(piece: &str) -> Duration {
    time(|place| {
        let place = usize::try_from(place).expect("a place");
        let characters = characters() - place;
        piece.chars().cycle().take(characters).collect()
    })
}

fn in_turn((first, count): (u32, u32)) -> Duration {
    time(|place| {
        let begin = place * DEFAULT_MAX_MESSAGE_CHARS;
        let codes = (begin..begin + DEFAULT_MAX_MESSAGE_CHARS).map(|step| first + step % count);
        codes.filter_map(char::from_u32).collect()
    })
}

#[test]
fn a_page_of_hostile_messages_opens_about_as_fast_as_one_of_ordinary_words() {
    // The fonts are read once.
    time(|place| format!("words {place} \u{1}"));
    let mut words = Duration::MAX;
    let mut hostile = [Duration::MAX; REPEATED.len() + IN_TURN.len()];
    for _ in 0..PAGE_TURNS {
        words = words.min(time(ordinary));
        let in_turn = IN_TURN.into_iter().map(in_turn);
        let times = REPEATED.into_iter().map(repeated).chain(in_turn);
        for (fastest, took) in hostile.iter_mut().zip(times) {
            *fastest = took.min(*fastest);
        }
    }
    let in_turn = IN_TURN.map(|(first, _)| format!("from U+{first:X}"));
    let pages = REPEATED.map(|piece| format!("{piece:?}")).into_iter();
    for (page, hostile) in pages.chain(in_turn).zip(hostile) {
        println!("{page}: {hostile:?}, words: {words:?}");
        assert!(
            hostile < words * SLOWER_AT_MOST,
            "{page}: {hostile:?}, words: {words:?}"
        );
    }
}

/// The time for a word grows with its length and not with the square of it:
/// eight times the letters take about eight times as long. It was sixty times
/// and more when the glyphs of a fallback font were looked for one by one.
///
/// A short word is over before a busy machine takes the core away, a long one
/// is not: against one long word stand as many short ones as have its letters.
#[test]
fn a_word_of_another_font_takes_as_long_as_it_is() {
    let mut app = App::new();
    theme::install(&mut app);
    let style = TextRole::Body.style();
    // The fonts are read once.
    app.measure_text(&OTHER_FONTS.concat(), &style);
    for letters in OTHER_FONTS {
        let time = |lengths: RangeInclusive<usize>| {
            let word = |length| letters.chars().cycle().take(length).collect();
            let words: Vec<String> = lengths.map(word).collect();
            let begun = Instant::now();
            for word in &words {
                app.measure_text(word, &style);
            }
            begun.elapsed()
        };
        let (mut short, mut long) = (Duration::MAX, Duration::MAX);
        // Each another length: what was laid out before is not laid out again.
        for turn in 0..WORD_TURNS {
            let length = 4000 - 8 * turn;
            short = short.min(time(length - 7..=length) / 8);
            long = long.min(time(8 * length..=8 * length));
        }
        println!("{letters:?}: {short:?}, then {long:?}");
        assert!(long < short * 20, "{letters:?}: {short:?}, then {long:?}");
    }
}
