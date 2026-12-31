//! Errors of the engine in words an owner can read, and other words of a plugin.

use parties_proto::limits::MAX_PLUGIN_LOG_LINE_LEN;

use crate::limits::MAX_REASON_LEN;

/// The cause of an error, without the way it took through the code.
pub(crate) fn of(error: &wasmtime::Error) -> String {
    let mut words = Vec::new();
    for cause in error.chain().map(ToString::to_string) {
        if !cause.contains("wasm backtrace:") {
            words.push(cause);
        }
    }
    cut(&words.join(": "))
}

/// A reason of the plugin's own, on one line and no longer than ours.
pub(crate) fn cut(reason: &str) -> String {
    let line = reason.replace(['\r', '\n'], " ");
    let end = line.floor_char_boundary(MAX_REASON_LEN);
    shown(&line.as_bytes()[..end])
}

/// The text of a line, cut, with nothing in it that moves a cursor.
pub(crate) fn shown(line: &[u8]) -> String {
    let cut = &line[..line.len().min(MAX_PLUGIN_LOG_LINE_LEN)];
    let mut text = String::with_capacity(cut.len());
    for character in String::from_utf8_lossy(cut).chars() {
        let shown = match character {
            '\t' => ' ',
            character if character.is_control() => char::REPLACEMENT_CHARACTER,
            character => character,
        };
        if text.len() + shown.len_utf8() > MAX_PLUGIN_LOG_LINE_LEN {
            break;
        }
        text.push(shown);
    }
    text
}
