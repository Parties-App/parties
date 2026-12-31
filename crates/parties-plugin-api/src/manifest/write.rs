//! `face.toml`: written by hand and not by the crate `toml`, whose way of
//! writing may change with its version, and with it the hash of the face.

use super::{ChannelKind, FaceManifest, Opens};

pub(super) fn face(face: &FaceManifest) -> String {
    let plugin = &face.plugin;
    let mut lines = vec!["[plugin]".to_owned()];
    let text = |lines: &mut Vec<String>, key: &str, value: &str| {
        lines.push(format!("{key} = {}", quoted(value)));
    };
    text(&mut lines, "id", plugin.id.as_str());
    text(&mut lines, "version", &plugin.version.to_string());
    text(&mut lines, "api", &plugin.api.to_string());
    text(&mut lines, "name", &plugin.name);
    text(&mut lines, "summary", &plugin.summary);
    text(&mut lines, "publisher", &plugin.publisher);
    if let Some(notice) = &plugin.notice {
        text(&mut lines, "notice", notice);
    }
    if let Some(activity) = &face.activity {
        let channels: Vec<String> = activity.channels.iter().map(channel).collect();
        lines.push("[activity]".to_owned());
        lines.push(format!("channels = [{}]", channels.join(", ")));
        lines.push(format!("per-channel = {}", activity.per_channel));
        let opens = match activity.opens {
            Opens::Page => "page",
            Opens::Nothing => "nothing",
        };
        text(&mut lines, "opens", opens);
    }
    for command in &face.commands {
        lines.push("[[command]]".to_owned());
        text(&mut lines, "name", &command.name);
        text(&mut lines, "summary", &command.summary);
        if let Some(arguments) = &command.arguments {
            text(&mut lines, "arguments", arguments);
        }
    }
    lines.push(String::new());
    lines.join("\n")
}

fn channel(kind: &ChannelKind) -> String {
    quoted(match kind {
        ChannelKind::Voice => "voice",
        ChannelKind::Text => "text",
    })
}

/// A string of TOML. None of these texts has a control character: they were
/// read by [`FaceManifest`], whose one free text, the publisher, is a name.
fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}
