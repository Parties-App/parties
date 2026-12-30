//! What people write to each other, as the client and the server read it for
//! more than its words.

use parties_proto::prost::Message as _;
use parties_proto::v2;

use super::super::common::fixtures;
use super::{Seeds, one_of_each, text};

pub fn all() -> [(&'static str, Seeds); 3] {
    [
        ("chat_message", messages()),
        ("chat_search", searches()),
        ("message_links", message_links()),
    ]
}

fn messages() -> Seeds {
    let mut messages = fixtures::messages();
    // One that says it mentions everyone, which it cannot.
    messages.push(v2::Message {
        plugin_id: "org.example.music".to_owned(),
        mentions: Some(v2::Mentions {
            everyone: true,
            ..v2::Mentions::default()
        }),
        text: "Now playing".to_owned(),
        ..messages[0].clone()
    });
    one_of_each(
        messages,
        |message| {
            (
                message.attachments.len(),
                message.reactions.len().min(1),
                message.system.is_some(),
                message.reply_to.is_some(),
                message.mentions.is_some(),
                message.plugin_id.is_empty(),
            )
        },
        |message| message.encode_to_vec(),
        1024,
    )
}

fn searches() -> Seeds {
    text(&[
        "message another",
        "say \"hi\" OR NOT c*",
        "text:a NEAR(b c)",
        "a.a.a.a",
        "Zażółć gęślą",
    ])
}

fn message_links() -> Seeds {
    text(&[
        "https://example.org/?id=1&host=https%3A%2F%2Fexample.org%2Fserver",
        "(see HTTP://user@[::1]:80/a_(b)), and <https://a.b/c[1]>.",
        "https://ru.wikipedia.org/wiki/\u{420}\u{443}\u{441}\u{44c}\u{bb}",
        "http:// xhttps://a.b file:///c:/x.exe",
        "https://a.b/\u{202e}gpj.exe\nhttps://c.d",
    ])
}
