//! `commands` and `chat`: what a plugin says to a member and to a channel.

use std::sync::Arc;
use std::time::Instant;

use parties_proto::limits::MAX_MESSAGE_CHARS_CEILING;
use parties_proto::plugins::check_answer_text;
use wasmtime::component::{Accessor, HasSelf};

use crate::bindings::parties::plugin::chat::{self, PostError};
use crate::bindings::parties::plugin::commands;
use crate::bindings::parties::plugin::types::Text;
use crate::plugin::Plugin;
use crate::texts::wire_text;
use crate::world::{ChannelId, CommandId, World};

impl commands::Host for Plugin {
    async fn answer(
        &mut self,
        command: CommandId,
        answer: Result<Text, Text>,
    ) -> wasmtime::Result<bool> {
        let answer = answer.map(wire_text).map_err(wire_text);
        let (Ok(text) | Err(text)) = &answer;
        if let Err(fault) = check_answer_text(text) {
            let line = format!("the answer to a command was not given: {fault}");
            self.shared.log.note(&line);
            return Ok(false);
        }
        let now = Instant::now();
        let is_first = self.shared.inbox().commands.answer(command, now);
        if is_first {
            self.shared.world.command_answered(command, Some(answer));
        }
        Ok(is_first)
    }
}

impl Plugin {
    /// The server, if the plugin may write there once more.
    fn chat(&mut self) -> Result<Arc<dyn World>, PostError> {
        if !self.capabilities.chat_post {
            return Err(PostError::NoSuchChannel);
        }
        if !self.shared.deeds.post(Instant::now()) {
            return Err(PostError::TooMany);
        }
        Ok(Arc::clone(&self.shared.world))
    }
}

impl chat::Host for Plugin {}

impl chat::HostWithStore<Plugin> for HasSelf<Plugin> {
    async fn post(
        store: &Accessor<Plugin, Self>,
        channel: ChannelId,
        text: String,
    ) -> wasmtime::Result<Result<u64, PostError>> {
        let most = MAX_MESSAGE_CHARS_CEILING as usize;
        if text.is_empty() || text.chars().count() > most {
            return Ok(Err(PostError::Invalid));
        }
        Ok(match store.with(|mut store| store.get().chat()) {
            Ok(world) => world.post(channel, text).await,
            Err(error) => Err(error),
        })
    }

    async fn delete(
        store: &Accessor<Plugin, Self>,
        message: u64,
    ) -> wasmtime::Result<Result<(), PostError>> {
        Ok(match store.with(|mut store| store.get().chat()) {
            Ok(world) => world.delete_post(message).await,
            Err(error) => Err(error),
        })
    }
}
