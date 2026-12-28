//! The text of a desktop file, by the Desktop Entry Specification 1.5.
//!
//! A path goes through two rules on its way into `Exec`: it is quoted as an
//! argument, if it has to be ([`exec`]), and then the value is escaped as every value is
//! ([`text`]). So one backslash of a path becomes four.

use std::collections::HashMap;
use std::path::Path;

use crate::services::ServiceError;

/// The group all keys here are in.
const GROUP: &str = "[Desktop Entry]";

/// What an argument of `Exec` may only hold in quotes, as the specification
/// lists it. A carriage return is not in its list, but systemd splits there.
const RESERVED: &[char] = &[
    ' ', '\t', '\n', '\r', '"', '\'', '\\', '>', '<', '~', '|', '&', ';', '$', '*', '?', '#', '(',
    ')', '`',
];

/// The value of `Exec` that starts `program` with `arguments`, which are the
/// client's own and need no quotes. The path has them only where it needs
/// them: `xdg-open` takes none away on a desktop it does not know (read in
/// its 1.2.1), and would find no program there.
///
/// # Errors
///
/// When a desktop file cannot name the program ([`path`]).
pub(super) fn exec(program: &Path, arguments: &str) -> Result<String, ServiceError> {
    let path = path(program)?;
    let mut quoted = String::new();
    for character in path.chars() {
        match character {
            '"' | '`' | '$' | '\\' => quoted.push('\\'),
            // Otherwise it begins a field code.
            '%' => quoted.push('%'),
            _ => {}
        }
        quoted.push(character);
    }
    Ok(if path.contains(RESERVED) {
        format!("\"{quoted}\" {arguments}")
    } else {
        format!("{quoted} {arguments}")
    })
}

/// `program` as the value of a key that holds a path alone (`TryExec`).
///
/// # Errors
///
/// A path that is not UTF-8, as the file has to be, or has an equals sign,
/// which the specification rules out in the path of a program.
pub(super) fn path(program: &Path) -> Result<&str, ServiceError> {
    program
        .to_str()
        .filter(|path| !path.contains('='))
        .ok_or_else(|| ServiceError::failed("a desktop file cannot name the path of this program"))
}

/// The text of a desktop file with these keys.
pub(super) fn text(keys: &[(&str, &str)]) -> String {
    let mut text = format!("{GROUP}\n");
    for (key, value) in keys {
        text.push_str(key);
        text.push('=');
        for character in value.chars() {
            match character {
                '\\' => text.push_str("\\\\"),
                '\n' => text.push_str("\\n"),
                '\r' => text.push_str("\\r"),
                '\t' => text.push_str("\\t"),
                other => text.push(other),
            }
        }
        text.push('\n');
    }
    text
}

/// The keys of the entry in the text of a desktop file, which anybody may
/// have changed. Lines that are none are passed over, and of two with one key
/// the last counts.
pub(super) fn keys(text: &str) -> HashMap<&str, String> {
    text.lines()
        .map(str::trim)
        .skip_while(|line| *line != GROUP)
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| line.split_once('='))
        .map(|(key, value)| (key.trim_end(), unescaped(value.trim_start())))
        .collect()
}

fn unescaped(value: &str) -> String {
    let mut text = String::new();
    let mut characters = value.chars();
    while let Some(character) = characters.next() {
        if character != '\\' {
            text.push(character);
            continue;
        }
        match characters.next() {
            Some('s') => text.push(' '),
            Some('n') => text.push('\n'),
            Some('t') => text.push('\t'),
            Some('r') => text.push('\r'),
            Some('\\') => text.push('\\'),
            Some(other) => text.extend(['\\', other]),
            None => text.push('\\'),
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt as _;

    use super::*;

    /// The line of the file that starts `program`.
    fn line(program: &str) -> String {
        let exec = exec(Path::new(program), "--it").expect("a path");
        let text = text(&[("Exec", &exec)]);
        let line = text.strip_prefix("[Desktop Entry]\n").expect("the group");
        line.to_owned()
    }

    #[test]
    fn a_path_without_reserved_characters_stands_bare() {
        for (program, written) in [
            ("/usr/bin/parties", "/usr/bin/parties"),
            (
                "/opt/Parties-2.0_x86+64@é.AppImage",
                "/opt/Parties-2.0_x86+64@é.AppImage",
            ),
            ("/100%u", "/100%%u"),
        ] {
            assert_eq!(line(program), format!("Exec={written} --it\n"));
        }
        for reserved in " \t\n\r\"'\\><~|&;$*?#()`".chars() {
            let line = line(&format!("/a{reserved}b"));
            assert!(line.starts_with("Exec=\"/a"), "{line}");
            assert!(line.ends_with("b\" --it\n"), "{line}");
        }
    }

    #[test]
    fn a_path_is_quoted_for_both_rules() {
        for (program, written) in [
            ("/home/one/My Apps/p", "/home/one/My Apps/p"),
            // The example of the specification: `\\$` for a dollar sign, and
            // four of them for a backslash.
            ("/a$b", r"/a\\$b"),
            (r"/a\b", r"/a\\\\b"),
            ("/a\"b", r#"/a\\"b"#),
            ("/a`b", r"/a\\`b"),
            ("/100 %u", "/100 %%u"),
            ("/a;b'c&d*", "/a;b'c&d*"),
            // No line of its own.
            ("/a\nHidden\tb\r", r"/a\nHidden\tb\r"),
        ] {
            assert_eq!(line(program), format!("Exec=\"{written}\" --it\n"));
        }
    }

    #[test]
    fn a_path_a_desktop_file_cannot_hold_is_an_error() {
        for bad in [OsStr::new("/a=b/parties"), OsStr::from_bytes(b"/a\xff")] {
            assert!(exec(Path::new(bad), "--it").is_err(), "{bad:?}");
            assert!(path(Path::new(bad)).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn what_was_written_reads_back() {
        for value in ["plain", "a b", r#"\ \\ \s "x" $ % ;"#, "a\nb\tc\rd", "a=b"] {
            let text = text(&[("Name", "x"), ("Exec", value)]);
            assert_eq!(text.lines().count(), 3, "{text}");
            let keys = keys(&text);
            assert_eq!(keys["Exec"], value);
            assert_eq!(keys["Name"], "x");
        }
    }

    #[test]
    fn a_file_somebody_else_changed_is_read_as_far_as_it_goes() {
        let read = keys(
            "# a comment\nHidden=before\n\n[Desktop Entry]\r\nno key\n#Hidden=comment\n\
             Hidden = true\nName=one\nName=two\nX=a\\sb\\qc\\\n[Desktop Action new]\nExec=other\n",
        );
        assert_eq!(read["Hidden"], "true");
        assert_eq!(read["Name"], "two");
        assert_eq!(read["X"], "a b\\qc\\");
        assert_eq!(read.len(), 3);
        assert!(keys("").is_empty());
        assert!(keys("[Desktop Entry]").is_empty());
    }
}
