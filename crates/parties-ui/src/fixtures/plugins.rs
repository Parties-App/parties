//! Plugins in the chat: one that goes by the name of a member, one with a long
//! name and no icon yet, and one that was removed since.

use super::{
    ATTACHMENT_SCOREBOARD, Pictures, chat::message, glass_shell, own_picture::sample_picture,
};
use crate::{
    model::{
        AuthorPicture, Avatar, ChatItem, Message, MessageId, PluginPicture, ReplyReference,
        ShellState,
    },
    msg,
};

/// The name a member and a plugin have.
pub const PLUGIN_NAMESAKE: &str = "Maks";
/// A message of that plugin, which has an icon and is pinned.
pub const MESSAGE_PLUGIN: MessageId = MessageId(20);
/// A message of the member of the same name.
pub const MESSAGE_NAMESAKE: MessageId = MessageId(21);
/// A member answers the plugin.
pub const MESSAGE_ANSWER: MessageId = MessageId(22);
/// A pinned message of the plugin with the long name.
pub const MESSAGE_PLUGIN_LONG: MessageId = MessageId(23);
/// A message of the plugin that was removed.
pub const MESSAGE_PLUGIN_GONE: MessageId = MessageId(24);
/// A member answers that one.
pub const MESSAGE_ANSWER_GONE: MessageId = MessageId(25);

/// The longest name a plugin may have, in one word.
const LONG_NAME: &str = "Donaudampfschifffahrtsgesellschaftskapitaensmuetzenabstimmungen1";

/// The party with a chat plugins write in, too.
pub fn glass_plugin_chat(pictures: &Pictures) -> ShellState {
    let member = |id: MessageId, name: &str, time: &str, text: &str| {
        message(id.0, name, &Avatar::monogram(name), time, text)
    };
    let plugin =
        |id: MessageId, (name, picture): (&str, PluginPicture), time: &str, text: &str| Message {
            avatar: AuthorPicture::Plugin(picture),
            ..member(id, name, time, text)
        };
    let answers = |original: &Message| {
        Some(ReplyReference {
            message: Some(original.id),
            author: original.author.clone(),
            avatar: original.avatar.clone(),
            excerpt: original.text.clone(),
        })
    };
    let shown = PluginPicture {
        icon: Some(sample_picture()),
        is_gone: false,
    };
    let gone = PluginPicture {
        icon: None,
        is_gone: true,
    };

    let vote = Message {
        pinned: true,
        ..plugin(
            MESSAGE_PLUGIN,
            (PLUGIN_NAMESAKE, shown),
            "21:20",
            "The vote is over: Skyline Arena has 5 of 8. The first round starts at half past nine.",
        )
    };
    let namesake = member(
        MESSAGE_NAMESAKE,
        PLUGIN_NAMESAKE,
        "21:21",
        "That was the plugin, not me. I voted for the other one.",
    );
    let answer = Message {
        reply_to: answers(&vote),
        ..member(MESSAGE_ANSWER, "Sara", "21:22", "Five of eight is enough.")
    };
    let long = Message {
        pinned: true,
        edited: true,
        ..plugin(
            MESSAGE_PLUGIN_LONG,
            (LONG_NAME, PluginPicture::default()),
            "21:24",
            "Four seats are left at the table in General.",
        )
    };
    let removed = plugin(
        MESSAGE_PLUGIN_GONE,
        ("Queue", gone),
        "21:25",
        "Next in the queue: nobody.",
    );
    let answer_to_removed = Message {
        reply_to: answers(&removed),
        ..member(MESSAGE_ANSWER_GONE, "Maya", "21:26", "Then I am next.")
    };

    let mut state = glass_shell(pictures);
    let said = [vote, namesake, answer, long, removed, answer_to_removed];
    state.chat.has_older = false;
    state.chat.items = [ChatItem::DayDivider(msg::day_today().to_owned())]
        .into_iter()
        .chain(said.into_iter().map(ChatItem::from))
        .collect();
    state
}

/// The same party, where the plugin with the name of a member wrote with a
/// picture (`ATTACHMENT_SCOREBOARD`). No server of ours lets one attach a file;
/// the window draws what another may send.
pub fn glass_plugin_picture(pictures: &Pictures) -> ShellState {
    let shell = glass_shell(pictures);
    let with_picture = shell.chat.message_of_picture(ATTACHMENT_SCOREBOARD);
    let mut state = glass_plugin_chat(pictures);
    if let (Some(from), Some(message)) = (with_picture, state.chat.message_mut(MESSAGE_PLUGIN)) {
        message.attachments.clone_from(&from.attachments);
    }
    state
}
