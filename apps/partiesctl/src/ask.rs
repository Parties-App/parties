//! What the person at the terminal is asked while a command runs: a yes, or
//! a secret. The questions go to standard error, so that standard output
//! holds the result alone.

use std::io::{BufRead, Read as _, Write};

use parties_identity::Zeroizing;

use crate::error::CtlError;
use crate::{MAX_SECRET_LEN, first_line, note, usage};

/// Reads a line from the terminal without showing what is typed, or says why
/// it cannot. `None` when standard input is no terminal: a secret is its first
/// line then.
pub type HiddenLine<'a> = Option<&'a dyn Fn() -> std::io::Result<Zeroizing<String>>>;

const STDIN: &str = "standard input";

/// Asks, and hears the answers.
pub struct Asker<'a> {
    pub(crate) stdin: &'a mut dyn BufRead,
    pub(crate) stderr: &'a mut dyn Write,
    pub(crate) hidden: HiddenLine<'a>,
}

impl Asker<'_> {
    /// Tells the person something.
    pub(crate) fn say(&mut self, text: &str) {
        note(self.stderr, text);
    }

    fn prompt(&mut self, text: &str) {
        let _ = write!(self.stderr, "{text} ");
        let _ = self.stderr.flush();
    }

    /// Whether the person says yes. Anything else, nothing included, is a
    /// no.
    pub(crate) fn agreed(&mut self, question: &str) -> Result<bool, CtlError> {
        self.prompt(&format!("{question} [y/N]"));
        let mut answer = String::new();
        (&mut *self.stdin)
            .take(MAX_SECRET_LEN as u64)
            .read_line(&mut answer)
            .map_err(|error| usage(format!("{STDIN}: {error}")))?;
        let answer = answer.trim();
        Ok(answer.eq_ignore_ascii_case("y") || answer.eq_ignore_ascii_case("yes"))
    }

    /// A secret, typed without an echo, or the first line of standard input
    /// when that is no terminal.
    pub(crate) fn secret(&mut self, what: &str) -> Result<Zeroizing<String>, CtlError> {
        let Some(hidden) = self.hidden else {
            return first_line(self.stdin, STDIN);
        };
        self.prompt(&format!("{what}:"));
        let typed = hidden();
        // The key that ended the line was not shown either.
        let _ = writeln!(self.stderr);
        let typed = typed.map_err(|error| usage(format!("the terminal: {error}")))?;
        first_line(&mut typed.as_bytes(), "the terminal")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asking<R>(
        stdin: &str,
        hidden: HiddenLine<'_>,
        ask: impl FnOnce(&mut Asker<'_>) -> R,
    ) -> (R, String) {
        let mut stderr = Vec::new();
        let answer = ask(&mut Asker {
            stdin: &mut stdin.as_bytes(),
            stderr: &mut stderr,
            hidden,
        });
        (answer, String::from_utf8(stderr).expect("text"))
    }

    #[test]
    fn only_a_yes_is_a_yes() {
        for (answer, agreed) in [
            ("y\n", true),
            ("Yes\r\n", true),
            ("n\n", false),
            ("yesterday\n", false),
            ("\n", false),
            ("", false),
        ] {
            let (said, asked) = asking(answer, None, |asker| asker.agreed("Allow it?"));
            assert_eq!(said, Ok(agreed), "{answer:?}");
            assert_eq!(asked, "Allow it? [y/N] ");
        }
    }

    #[test]
    fn a_secret_is_typed_without_an_echo_at_a_terminal_and_read_from_a_pipe() {
        let typed = || Ok("hush".to_owned().into());
        let (secret, asked) = asking("not this\n", Some(&typed), |asker| asker.secret("Token"));
        assert_eq!(
            secret.map(|secret| secret.to_string()),
            Ok("hush".to_owned())
        );
        assert_eq!(asked, "Token: \n");
        let (secret, asked) = asking("piped\nmore\n", None, |asker| asker.secret("Token"));
        assert_eq!(
            secret.map(|secret| secret.to_string()),
            Ok("piped".to_owned())
        );
        assert_eq!(asked, "", "nobody is there to be asked");
        // What comes on standard input is never taken for what nobody could
        // type.
        let nothing = || Ok(String::new().into());
        let no_keys = || Err(std::io::Error::other("use a pipe"));
        for hidden in [&nothing as &dyn Fn() -> _, &no_keys] {
            let (secret, _) = asking("shown\n", Some(hidden), |asker| asker.secret("Token"));
            assert!(secret.is_err());
        }
    }
}
