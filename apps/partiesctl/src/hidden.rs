//! A line typed at a terminal that shows none of it: a secret.

use std::io;

use console::{Key, Term};
use parties_identity::Zeroizing;
use partiesctl::MAX_SECRET_LEN;

/// What to do where a line cannot be typed unseen.
const USE_A_PIPE: &str = "give the secret on standard input instead, from a pipe or out of a file";

/// Reads a line from the terminal that is standard input. It is for a
/// terminal alone; a pipe is read as it is.
///
/// # Errors
///
/// Nobody would see the question, no key can be read, or the person gave up.
/// The terminal shows what is typed again then, as it does after a line.
pub fn line() -> io::Result<Zeroizing<String>> {
    // The question goes there, and a terminal of `console` is one that it
    // could write to.
    let term = Term::stderr();
    if !term.is_term() {
        let why = format!("standard error is none, so nobody would see the question: {USE_A_PIPE}");
        return Err(io::Error::other(why));
    }
    let cannot = |error| io::Error::other(format!("no key can be read ({error}): {USE_A_PIPE}"));
    let _unseen = unseen::Unseen::new().map_err(cannot)?;
    let mut keys = 0_usize;
    typed(cfg!(unix), || {
        let key = unseen::next_key(&term);
        keys += 1;
        // Git Bash says that it is a terminal, and gives no keys.
        if keys == 1 { key.map_err(cannot) } else { key }
    })
}

/// Puts a line together from keys, up to the one that ends it. A line that
/// cannot be taken is read to its end all the same: what was left of it would
/// be typed into the shell for everybody to see.
///
/// `unknown_is_lost`: what a key that `console` does not know means. Outside
/// Windows it is a character of which not every byte came; on Windows it is
/// Ctrl, a function key and others that type nothing.
fn typed(
    unknown_is_lost: bool,
    mut next: impl FnMut() -> io::Result<Key>,
) -> io::Result<Zeroizing<String>> {
    // As long as it may get: a longer one would leave a copy behind when it
    // is moved.
    let mut line = Zeroizing::new(String::with_capacity(MAX_SECRET_LEN + char::MAX.len_utf8()));
    let mut codes = Codes::default();
    let mut refused = None;
    loop {
        let key = match next() {
            // Half a character: `console` takes it and goes on.
            Err(error) if error.kind() == io::ErrorKind::InvalidData => {
                refused.get_or_insert(error);
                continue;
            }
            key => key?,
        };
        if codes.has_begun(&key) {
            let why = format!("a character that only its code gives cannot be read: {USE_A_PIPE}");
            refused.get_or_insert(io::Error::other(why));
        }
        match key {
            Key::Enter => return refused.map_or(Ok(line), Err),
            Key::Backspace => {
                line.pop();
            }
            // Ctrl-U, which takes the line back at every other question.
            Key::Char('\u{15}') => line.clear(),
            // As a key, and as the character of it.
            Key::CtrlC | Key::Char('\u{3}') => {
                return Err(io::Error::new(io::ErrorKind::Interrupted, "given up"));
            }
            // No setting takes one. That is for the server to say, not to be
            // hidden from whoever pasted it.
            Key::Tab => line.push('\t'),
            Key::Char(character) => line.push(character),
            Key::Unknown if unknown_is_lost => {
                let why = format!("a character did not come whole: {USE_A_PIPE}");
                refused.get_or_insert(io::Error::other(why));
            }
            // A function key, or Alt with a letter: `console` reads the start
            // of what it sends, and the rest comes as if it were typed.
            Key::UnknownEscSeq(_) => {
                let why = format!("a key was pressed that types nothing: {USE_A_PIPE}");
                refused.get_or_insert(io::Error::other(why));
            }
            _ => {}
        }
        if line.len() > MAX_SECRET_LEN {
            refused.get_or_insert(io::Error::other("the line is too long"));
            line.clear();
        }
    }
}

/// Finds the characters of the Windows console that no key types. They come as
/// their code, digit by digit while Alt is held, also when they are pasted.
/// `console` gives the digits as keys it does not know and leaves out the
/// character they end in, so a line with one would be another line.
#[derive(Default)]
struct Codes {
    /// The keys in a row since Alt that typed nothing.
    since_alt: Option<u8>,
}

impl Codes {
    /// Whether this key is the second digit of one. The Alt of `AltGr` comes
    /// again and again while it is held, and with it a single key that types
    /// nothing: the Ctrl it stands for, or a dead key.
    fn has_begun(&mut self, key: &Key) -> bool {
        self.since_alt = match key {
            Key::Alt => Some(0),
            Key::Shift => self.since_alt,
            Key::Unknown => self.since_alt.map(|keys| keys.saturating_add(1)),
            _ => None,
        };
        self.since_alt.is_some_and(|keys| keys > 1)
    }
}

/// Windows shows no key that is read by itself, and ends the program at
/// Ctrl-C as at any other time: nothing about the terminal is changed.
#[cfg(windows)]
mod unseen {
    use std::io;

    use console::{Key, Term};

    pub struct Unseen;

    impl Unseen {
        pub fn new() -> io::Result<Self> {
            Ok(Self)
        }
    }

    pub fn next_key(term: &Term) -> io::Result<Key> {
        term.read_key()
    }
}

/// Elsewhere the terminal shows what is typed unless it is told not to, and
/// `console` tells it for one key at a time. What is pasted comes faster than
/// that. Ctrl-C comes as a key, so that the terminal is set back before the
/// program ends.
#[cfg(unix)]
mod unseen {
    use std::io;

    use console::{Key, Term};
    use rustix::termios::{LocalModes, OptionalActions, Termios, tcgetattr, tcsetattr};

    pub struct Unseen {
        before: Termios,
    }

    impl Unseen {
        pub fn new() -> io::Result<Self> {
            let stdin = io::stdin();
            let before = tcgetattr(&stdin)?;
            let mut unseen = before.clone();
            unseen
                .local_modes
                .remove(LocalModes::ECHO | LocalModes::ICANON | LocalModes::ISIG);
            tcsetattr(&stdin, OptionalActions::Flush, &unseen)?;
            Ok(Self { before })
        }
    }

    impl Drop for Unseen {
        fn drop(&mut self) {
            // There is nobody to tell.
            let _ = tcsetattr(io::stdin(), OptionalActions::Flush, &self.before);
        }
    }

    pub fn next_key(term: &Term) -> io::Result<Key> {
        term.read_key_raw()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What comes of these keys; nothing is typed after them.
    fn after(keys: &[Key]) -> io::Result<String> {
        after_on(false, keys)
    }

    fn after_on(unix: bool, keys: &[Key]) -> io::Result<String> {
        let mut keys = keys.iter().cloned();
        let line = typed(unix, || {
            keys.next().ok_or_else(|| io::Error::other("no more keys"))
        });
        assert_eq!(keys.len(), 0, "the shell would read the rest");
        line.map(|line| line.to_string())
    }

    fn chars(text: &str) -> Vec<Key> {
        text.chars().map(Key::Char).collect()
    }

    #[test]
    fn a_line_is_what_was_typed_without_what_was_taken_back() {
        use Key::{Backspace, Enter};
        for (before, back, behind, line) in [
            ("", 0, "", ""),
            ("hush", 0, "", "hush"),
            ("hushh", 1, "", "hush"),
            ("gr\u{fc}\u{df}", 1, "n", "gr\u{fc}n"),
            ("a\u{1f511}", 1, "b", "ab"),
            ("ab", 5, "c", "c"),
            ("a\u{15}b", 0, "", "b"),
        ] {
            let mut keys = chars(before);
            keys.extend(vec![Backspace; back]);
            keys.extend(chars(behind));
            keys.push(Enter);
            assert_eq!(after(&keys).expect("a line"), line, "{before:?} {back}");
        }
    }

    #[test]
    fn a_key_that_types_nothing_changes_nothing_and_a_tab_is_not_dropped() {
        let keys = [
            Key::Char('a'),
            Key::ArrowLeft,
            Key::Unknown,
            Key::Shift,
            Key::Tab,
            Key::Char('b'),
            Key::Enter,
        ];
        assert_eq!(after(&keys).expect("a line"), "a\tb");
    }

    /// What the Windows console sends for a character that the keyboard has not,
    /// and what it sends for AltGr, which types one.
    #[test]
    fn a_character_that_would_be_missing_is_refused_and_alt_gr_is_not() {
        use Key::{Alt, Char, Enter, Shift, Unknown};
        let code = [Char('a'), Alt, Unknown, Unknown, Unknown, Char('b'), Enter];
        let error = after(&code).expect_err("a character is missing");
        assert!(error.to_string().contains("from a pipe"), "{error}");

        let ctrl = Unknown;
        let held = [&ctrl, &Alt, &ctrl, &Alt, &ctrl, &Alt, &Char('@')];
        let dead = [&ctrl, &Alt, &Shift, &Unknown, &Char('\u{f5}')];
        let keys = held
            .into_iter()
            .chain(dead)
            .chain([&Unknown, &Unknown, &Enter]);
        let keys: Vec<Key> = keys.cloned().collect();
        assert_eq!(after(&keys).expect("a line"), "@\u{f5}");
    }

    /// What `console` makes of the bytes of a terminal outside Windows. The
    /// keys that move the cursor it knows, so they are none of these.
    #[test]
    fn a_terminal_that_gives_a_character_in_part_gives_no_line() {
        use Key::{ArrowUp, Char, Del, End, Enter, Escape, Home, Unknown, UnknownEscSeq};
        // F5, which leaves its last character behind.
        let function_key = UnknownEscSeq(vec!['[', '1', '5']);
        for lost in [vec![Unknown], vec![function_key, Char('~')]] {
            let keys = [vec![Char('a')], lost, vec![Char('b'), Enter]].concat();
            let error = after_on(true, &keys).expect_err("it would be another secret");
            assert!(error.to_string().contains("from a pipe"), "{error}");
        }
        let known = [Char('a'), ArrowUp, Del, End, Home, Escape, Enter];
        assert_eq!(after_on(true, &known).expect("a line"), "a");
    }

    #[test]
    fn a_line_that_does_not_end_as_one_is_none() {
        for ctrl_c in [Key::CtrlC, Key::Char('\u{3}')] {
            let error = after(&[Key::Char('a'), ctrl_c]).expect_err("given up");
            assert_eq!(error.kind(), io::ErrorKind::Interrupted);
        }
        assert!(after(&chars("a")).is_err(), "the terminal is gone");

        let mut keys = chars(&"a".repeat(MAX_SECRET_LEN));
        keys.push(Key::Enter);
        assert_eq!(after(&keys).expect("a line").len(), MAX_SECRET_LEN);
        keys.insert(0, Key::Char('a'));
        assert!(after(&keys).is_err());
    }

    /// The rest of it is a rest of the secret, and the shell reads next.
    #[test]
    fn half_a_character_is_refused_at_the_end_of_the_line() {
        let half = || io::Error::from(io::ErrorKind::InvalidData);
        let keys = [Err(half()), Ok(Key::Char('a')), Ok(Key::Enter)];
        let mut keys = keys.into_iter();
        let line = typed(false, || keys.next().expect("a key"));
        assert_eq!(
            line.expect_err("no line").kind(),
            io::ErrorKind::InvalidData
        );
        assert_eq!(keys.len(), 0);
    }
}
