//! What a server says of its plugins: their list and what one wrote.

use core::mem::discriminant;

use parties_proto::limits::{MAX_PLUGIN_LOG_LINE_LEN, MAX_PLUGIN_LOG_LINES, MAX_PLUGINS};
use parties_proto::plugins;
use parties_proto::v2::{FetchPluginLogResult, PluginPage};

use super::{FROM_SERVER, room};
use crate::Reached;
use crate::alloc::bounded;

/// The list, out of a frame of this length.
pub(super) fn list(len: usize, page: PluginPage) -> Reached {
    let read = bounded(room(len, FROM_SERVER), || plugins::listed(page));
    if let Ok(read) = &read {
        assert!(read.len() <= MAX_PLUGINS);
        let again = plugins::listed(plugins::page(read.clone()));
        assert_eq!(again.as_ref(), Ok(read), "a list changed on its way");
    }
    Reached::at(("plugins", read.err().map(|e| discriminant(&e))))
}

/// The log of a plugin, which a reader checks before it shows any of it.
pub(super) fn log(len: usize, log: FetchPluginLogResult) -> Reached {
    let checked = bounded(room(len, FROM_SERVER), || plugins::check_log(&log));
    let lines = log.lines.len();
    if checked.is_ok() {
        assert!(lines <= MAX_PLUGIN_LOG_LINES);
        assert!(
            log.lines
                .iter()
                .all(|line| line.text.len() <= MAX_PLUGIN_LOG_LINE_LEN)
        );
    }
    // What a server makes of these lines, a reader takes.
    let again = plugins::log(log.lines);
    assert!(again.lines.len() <= lines.min(MAX_PLUGIN_LOG_LINES));
    if checked.is_ok() {
        assert_eq!(
            plugins::check_log(&again),
            Ok(()),
            "a log changed on its way"
        );
    }
    Reached::at((
        "the log of a plugin",
        checked.err().map(|e| discriminant(&e)),
    ))
}
