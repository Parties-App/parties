//! What is left of the texts of a plugin.

use parties_proto::plugins::{Lines, readable};
use parties_proto::text::is_forbidden_in_names;
use parties_proto::v2::PluginInfo;

/// A text that names something: without everything that is not seen, or that
/// changes how the text beside it is seen.
pub(super) fn line(text: &str) -> String {
    let seen: String = (text.chars())
        .filter(|character| !is_forbidden_in_names(*character))
        .collect();
    seen.trim().to_owned()
}

/// A sentence of a plugin, in one paragraph. Empty when there is nothing in it
/// that anybody can see.
pub(super) fn words(text: &str) -> String {
    if line(text).is_empty() {
        return String::new();
    }
    readable(text, Lines::One).trim().to_owned()
}

/// Whether the server has read the package: before that it sends no name.
pub(super) fn is_read(info: &PluginInfo) -> bool {
    !line(&info.name).is_empty()
}

/// What a plugin is called: by its name, or by its id while there is none.
pub(in crate::live) fn plugin_name(info: &PluginInfo) -> String {
    let name = line(&info.name);
    if name.is_empty() {
        line(&info.id)
    } else {
        name
    }
}
