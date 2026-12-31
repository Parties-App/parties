//! What a plugin writes into the chat of a channel
//! (`docs/architecture/21-plugins.md` section 6).
//!
//! The author of such a message is no member: it has a number of its own, one
//! for every name a plugin ever wrote under ([`PluginAuthor`]), which stays
//! when the plugin goes.

use parties_perm::{ChannelId, UserId};
use parties_plugin_api::manifest::{Asked, Capability, PluginId};
use parties_plugin_host::world::PostError;
use parties_proto::ids::MessageId;
use parties_proto::limits::MAX_DISPLAY_NAME_CHARS;
use parties_proto::text;

use super::super::World;
use super::AskingPlugin;
use crate::bounds::MAX_PLUGIN_AUTHORS;
use crate::plugins::{PluginAuthor, PluginFacts};
use crate::storage::{Mentions, NewMessage};

impl World {
    /// The plugin that is the author of a message, if one is.
    pub(in crate::world) fn plugin_of(&self, author: Option<UserId>) -> Option<&PluginAuthor> {
        self.d.plugin_authors.get(&author?)
    }
}

impl AskingPlugin<'_> {
    /// Writes a message into the chat of a channel, and says which it is. It
    /// notifies nobody, and no slow mode holds it: how much a plugin writes is
    /// bounded by its host.
    ///
    /// # Errors
    ///
    /// [`PostError::NoSuchChannel`] where the plugin may not write, whatever
    /// the reason; [`PostError::Invalid`] for a text no message may have;
    /// [`PostError::TooMany`] when the server cannot take it now.
    pub fn post(&mut self, channel: u64, text: &str) -> Result<u64, PostError> {
        let channel = self.writes_in(ChannelId(channel))?;
        let max_chars = text::max_message_chars(self.world.d.settings.max_message_chars);
        text::message(text, max_chars, 0).map_err(|_| PostError::Invalid)?;
        let (author, new) = self.author()?;
        let id = MessageId(self.world.next_id());
        let written = self.world.persist(|tx| {
            if let Some(new) = &new {
                tx.insert_plugin_author(author, new)?;
            }
            tx.insert_message(&NewMessage {
                id,
                channel,
                author: Some(author),
                text,
                reply_to: None,
                mentions: &Mentions::default(),
                attachments: &[],
                system: None,
            })
        });
        // Why is in the outcome.
        written.map_err(|_| PostError::TooMany)?;
        if let Some(new) = new {
            self.world.d.plugin_authors.insert(author, new);
        }
        // It is written, whether or not it can be read back at this moment.
        let _ = self.world.announce_message(channel, id);
        Ok(id.0)
    }

    /// Deletes a message this plugin wrote, in a channel it may write in.
    ///
    /// # Errors
    ///
    /// [`PostError::NoSuchChannel`] for every message that is not one of
    /// those; [`PostError::TooMany`] when the server cannot do it now.
    pub fn delete_post(&mut self, message: u64) -> Result<(), PostError> {
        let head = self
            .world
            .read(|storage| storage.message_head(MessageId(message)));
        let head = head.map_err(|_| PostError::TooMany)?;
        let is_own = |author| {
            let plugin = self.world.plugin_of(author);
            plugin.is_some_and(|plugin| plugin.plugin == self.plugin.id)
        };
        let head = head.filter(|head| is_own(head.author));
        let head = head.ok_or(PostError::NoSuchChannel)?;
        self.writes_in(head.channel)?;
        let gone = self.world.take_message_away(&head, None);
        gone.map_err(|_| PostError::TooMany)
    }

    /// The channel, if the plugin may write there.
    fn writes_in(&self, channel: ChannelId) -> Result<ChannelId, PostError> {
        let capability = Asked::For(Capability::ChatPost).to_string();
        self.channel(channel)
            .filter(|_| self.plugin.approved.contains(&capability))
            .map(|channel| channel.id)
            .ok_or(PostError::NoSuchChannel)
    }

    /// The number the plugin writes under now, and what it stands for when it
    /// is new.
    fn author(&mut self) -> Result<(UserId, Option<PluginAuthor>), PostError> {
        let plugin = self.plugin.id.clone();
        let facts = self.world.package_state(&plugin).facts();
        let author = PluginAuthor {
            name: written_name(&facts.map(PluginFacts::name).unwrap_or_default(), &plugin),
            plugin,
        };
        let mut authors = self.world.d.plugin_authors.iter();
        if let Some((id, _)) = authors.find(|(_, known)| **known == author) {
            return Ok((*id, None));
        }
        if self.world.d.plugin_authors.len() >= MAX_PLUGIN_AUTHORS {
            if let Some(desk) = &mut self.world.plugins {
                desk.runs.unnamed(&author.plugin);
            }
            return Err(PostError::TooMany);
        }
        Ok((UserId(self.world.next_id()), Some(author)))
    }
}

/// The name a plugin writes under: that of its manifest, made to fit the rule
/// for the names of members, since it stands where theirs do. Its id when
/// nothing of the name is left.
fn written_name(name: &str, plugin: &PluginId) -> String {
    let id = plugin.as_str();
    fitting(name)
        .or_else(|| fitting(id))
        .unwrap_or_else(|| id.to_owned())
}

fn fitting(name: &str) -> Option<String> {
    let visible = name.chars().filter(|c| !text::is_forbidden_in_names(*c));
    let visible: String = visible.collect();
    let visible = visible.trim();
    if visible.is_empty() {
        return None;
    }
    if let Ok(name) = text::display_name(visible) {
        return Some(name.into_owned());
    }
    let start: String = visible.chars().take(MAX_DISPLAY_NAME_CHARS - 1).collect();
    let cut = format!("{}\u{2026}", start.trim_end());
    text::display_name(&cut).ok().map(|name| name.into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plugin_writes_under_a_name_every_client_shows() {
        let plugin = PluginId::parse("org.example.music").expect("an id");
        for (name, written) in [
            ("Music", "Music"),
            (" Mu\u{202e}sic\n", "Music"),
            ("Cafe\u{301}", "Caf\u{e9}"),
            ("", "org.example.music"),
            ("\u{200b} \u{2060}", "org.example.music"),
            (
                "Thirty-two characters and no more",
                "Thirty-two characters and no mo\u{2026}",
            ),
            (
                "Thirty-two characters and no      more",
                "Thirty-two characters and no\u{2026}",
            ),
        ] {
            let name = written_name(name, &plugin);
            assert_eq!(name, written);
            assert_eq!(text::display_name(&name).as_deref(), Ok(written));
        }
        let long = format!("{}.{}", "a".repeat(30), "b".repeat(30));
        let plugin = PluginId::parse(&long).expect("an id");
        assert_eq!(
            written_name("", &plugin),
            format!("{}\u{2026}", &long[..31])
        );
    }
}
