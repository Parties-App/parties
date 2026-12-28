//! A client with a chat in front, for the tests that send something.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use parties_phone::call::CallNotice;
use parties_phone::call_watch::CallDisplay;
use parties_phone::client::{Client, Services};
use parties_ui::Command;
use parties_ui::model::{Chat, ChatItem, Message};

use crate::common::{STEP, shows, signed_in};

/// What the call is told is of no interest here.
pub struct AnyCall;

impl CallDisplay for AnyCall {
    fn show(&self, _notice: Option<&CallNotice>) {}
}

/// Waits until `look` finds something.
#[track_caller]
pub fn soon<T>(what: &str, mut look: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + STEP;
    loop {
        if let Some(found) = look() {
            return found;
        }
        assert!(Instant::now() < deadline, "{what} never came");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// A client with the first text channel of the party of `link` in front.
pub fn in_a_chat(data: &Path, services: Services, link: &str) -> Client {
    let client = signed_in(data, Arc::new(AnyCall), services, link);
    open_the_chat(&client);
    client
}

/// Brings the first text channel of the party in front of `client` to the front.
pub fn open_the_chat(client: &Client) {
    // The window is at the party before it has heard of the channels there.
    let channel = soon("a text channel", || {
        let state = client.model().snapshot();
        state.text_channels.first().map(|channel| channel.id)
    });
    client.model().dispatch(Command::SelectChannel(channel));
    shows(client, "the chat", |state| {
        state.chat.channel == channel && !state.chat.loading
    });
}

pub fn messages(chat: &Chat) -> impl Iterator<Item = &Message> {
    chat.items.iter().filter_map(|item| match item {
        ChatItem::Message(message) => Some(&**message),
        _ => None,
    })
}
