//! What `check-config` says of the plugins that come with the server.

use core::fmt::Write as _;

use parties_server::net::included::look_into;

use crate::config::Config;

/// The folder, what the server would offer of it, and what it would leave out
/// and why. Looks into the folder as the server does at its start.
pub(super) fn said(config: &Config) -> String {
    let Some(plugins) = &config.plugins else {
        return "none: plugins are off ([plugins] enabled)".to_owned();
    };
    let Some(folder) = plugins.included_folder() else {
        return "none: nobody names a folder, and where this program is cannot be found out"
            .to_owned();
    };
    let mut text = folder.dir.display().to_string();
    let found = match look_into(&folder.dir) {
        Ok(found) => found,
        Err(error) if folder.is_named => {
            let _ = write!(text, ": cannot be read, none is offered: {error}");
            return text;
        }
        Err(error) => {
            let _ = write!(text, ": none ({error})");
            return text;
        }
    };
    let _ = write!(text, ": {} can be added", found.plugins.len());
    for plugin in &found.plugins {
        let facts = &plugin.facts;
        let _ = write!(text, "\n  {} {}", facts.id, facts.version);
    }
    for (file, why) in &found.left_out {
        let _ = write!(text, "\n  left out: {}: {why}", file.display());
    }
    if found.has_more {
        text.push_str("\n  there is more in the folder than the server looks at");
    }
    text
}
