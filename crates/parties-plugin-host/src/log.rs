//! What a plugin writes to its standard output and error, and what the host
//! has to say about it.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Instant, SystemTime};

use parties_proto::limits::MAX_PLUGIN_LOG_LINE_LEN;

use crate::limits::{LOG_WINDOW, MAX_LOG_LEN, MAX_LOG_LINES};

/// Who wrote a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogSource {
    /// The plugin, to its standard output.
    Output,
    /// The plugin, to its standard error.
    Error,
    /// The host.
    Host,
}

/// One line of the log.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogLine {
    /// When it was written.
    pub at: SystemTime,
    /// Who wrote it.
    pub source: LogSource,
    /// Without an end of line and without any other control character.
    pub text: String,
}

/// What a line counts beside its text.
const LINE_LEN: usize = size_of::<LogLine>();

/// The log of one plugin. It outlives a run: whoever wants to know why the
/// last one ended reads it here.
#[derive(Debug, Default)]
pub struct Log {
    kept: Mutex<Kept>,
}

#[derive(Debug, Default)]
struct Kept {
    lines: VecDeque<LogLine>,
    bytes: usize,
    window: Option<Window>,
}

/// The lines since a moment.
#[derive(Debug)]
struct Window {
    since: Instant,
    written: u32,
    left_out: u64,
}

impl Log {
    /// The lines that are kept, the oldest first.
    #[must_use]
    pub fn lines(&self) -> Vec<LogLine> {
        self.lock().lines.iter().cloned().collect()
    }

    /// A line of the host.
    pub(crate) fn note(&self, text: &str) {
        self.line(LogSource::Host, text.as_bytes(), Instant::now());
    }

    /// A line of the host, or of the server around it, that is there however
    /// much the plugin wrote. Only for what the plugin cannot bring about often:
    /// why a run ended, for one that fails begins anew only after a while, and
    /// what is said once in a run.
    pub fn note_always(&self, text: &str) {
        self.lock().push(LogSource::Host, shown(text.as_bytes()));
    }

    fn line(&self, source: LogSource, line: &[u8], now: Instant) {
        let mut kept = self.lock();
        let passed = |window: &Window| now.saturating_duration_since(window.since) >= LOG_WINDOW;
        if kept.window.as_ref().is_none_or(passed) {
            let before = kept.window.replace(Window {
                since: now,
                written: 0,
                left_out: 0,
            });
            let left_out = before.map_or(0, |window| window.left_out);
            if left_out > 0 {
                kept.push(LogSource::Host, format!("{left_out} lines were left out"));
            }
        }
        let Some(window) = &mut kept.window else {
            return;
        };
        if window.written >= MAX_LOG_LINES {
            window.left_out += 1;
            return;
        }
        window.written += 1;
        kept.push(source, shown(line));
    }

    fn lock(&self) -> MutexGuard<'_, Kept> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Kept {
    fn push(&mut self, source: LogSource, text: String) {
        self.bytes += text.len() + LINE_LEN;
        self.lines.push_back(LogLine {
            at: SystemTime::now(),
            source,
            text,
        });
        while self.bytes > MAX_LOG_LEN {
            let Some(oldest) = self.lines.pop_front() else {
                break;
            };
            self.bytes -= oldest.text.len() + LINE_LEN;
        }
    }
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

/// Makes lines of what is written to one of the two outputs. It keeps the
/// start of the line that is not over, and no more of it than is shown.
#[derive(Debug)]
pub(crate) struct LineWriter {
    log: Arc<Log>,
    source: LogSource,
    line: Vec<u8>,
}

impl LineWriter {
    pub(crate) fn new(log: Arc<Log>, source: LogSource) -> Self {
        Self {
            log,
            source,
            line: Vec::new(),
        }
    }

    pub(crate) fn write(&mut self, bytes: &[u8], now: Instant) {
        for part in bytes.split_inclusive(|byte| *byte == b'\n') {
            let (text, ends) = match part.strip_suffix(b"\n") {
                Some(text) => (text, true),
                None => (part, false),
            };
            let room = MAX_PLUGIN_LOG_LINE_LEN - self.line.len();
            self.line.extend_from_slice(&text[..text.len().min(room)]);
            if ends {
                self.finish(now);
            }
        }
    }

    fn finish(&mut self, now: Instant) {
        let line = std::mem::take(&mut self.line);
        let line = line.strip_suffix(b"\r").unwrap_or(&line);
        self.log.line(self.source, line, now);
    }
}

impl Drop for LineWriter {
    /// The last words of a program that broke off.
    fn drop(&mut self) {
        if !self.line.is_empty() {
            self.finish(Instant::now());
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn texts(log: &Log) -> Vec<String> {
        log.lines().into_iter().map(|line| line.text).collect()
    }

    #[test]
    fn a_line_comes_in_parts_and_is_cut() {
        let log = Arc::new(Log::default());
        let now = Instant::now();
        let mut writer = LineWriter::new(Arc::clone(&log), LogSource::Output);
        writer.write(b"one\r\ntw", now);
        writer.write(b"o\x1b[2J\n", now);
        for _ in 0..100 {
            writer.write(&[b'x'; 100], now);
        }
        assert!(writer.line.capacity() <= 2 * MAX_PLUGIN_LOG_LINE_LEN);
        writer.write(b"\nlast words", now);
        drop(writer);
        let long = "x".repeat(MAX_PLUGIN_LOG_LINE_LEN);
        assert_eq!(
            texts(&log),
            ["one", "two\u{fffd}[2J", long.as_str(), "last words"]
        );
    }

    #[test]
    fn a_line_does_not_grow_when_its_characters_are_replaced() {
        for byte in [b'\x01', 0xff] {
            let text = shown(&[byte; 2 * MAX_PLUGIN_LOG_LINE_LEN]);
            assert!(text.len() <= MAX_PLUGIN_LOG_LINE_LEN, "{}", text.len());
            assert!(text.chars().all(|shown| shown == '\u{fffd}'));
        }
    }

    #[test]
    fn a_minute_has_a_hundred_lines_and_says_how_many_are_missing() {
        let log = Arc::new(Log::default());
        let start = Instant::now();
        let mut writer = LineWriter::new(Arc::clone(&log), LogSource::Error);
        for _ in 0..150 {
            writer.write(b"again\n", start);
        }
        assert_eq!(log.lines().len(), 100);
        writer.write(b"later\n", start + Duration::from_secs(59));
        assert_eq!(log.lines().len(), 100);
        writer.write(b"later\n", start + Duration::from_secs(60));
        assert_eq!(texts(&log)[100..], ["51 lines were left out", "later"]);
    }

    #[test]
    fn the_newest_mebibyte_is_kept() {
        let log = Arc::new(Log::default());
        let start = Instant::now();
        let mut writer = LineWriter::new(Arc::clone(&log), LogSource::Output);
        let long = [b'x'; MAX_PLUGIN_LOG_LINE_LEN];
        for minute in 0..20 {
            for _ in 0..MAX_LOG_LINES {
                writer.write(&long, start + minute * LOG_WINDOW);
                writer.write(b"\n", start + minute * LOG_WINDOW);
            }
        }
        writer.write(b"newest\n", start + 20 * LOG_WINDOW);
        let lines = log.lines();
        let bytes: usize = lines.iter().map(|line| line.text.len() + LINE_LEN).sum();
        assert!((MAX_LOG_LEN - 2 * MAX_PLUGIN_LOG_LINE_LEN..=MAX_LOG_LEN).contains(&bytes));
        assert_eq!(lines.last().expect("a line").text, "newest");
    }
}
