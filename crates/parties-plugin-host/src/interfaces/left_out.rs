//! `audio`, `commands`, `chat` and `voice`: part 2b of the first step
//! (docs/architecture/21-plugins.md, section 17). Until then they refuse,
//! each with the nearest word its interface has for that.

use wasmtime::component::{Access, Accessor, HasSelf, Resource, StreamReader};

use crate::bindings::parties::plugin::audio::{self, Layout, PlayError, Sound};
use crate::bindings::parties::plugin::chat::{self, PostError};
use crate::bindings::parties::plugin::voice::{self, Heard, ListenError};
use crate::bindings::parties::plugin::{commands, events};
use crate::plugin::Plugin;
use crate::world::{ActivityId, ChannelId, CommandId, Text};

impl events::Host for Plugin {}

impl audio::Host for Plugin {}

impl audio::HostWithStore<Plugin> for HasSelf<Plugin> {
    fn play(
        mut store: Access<'_, Plugin, Self>,
        _activity: ActivityId,
        _layout: Layout,
        mut samples: StreamReader<u8>,
    ) -> wasmtime::Result<Result<Resource<Sound>, PlayError>> {
        samples.close(&mut store)?;
        Ok(Err(PlayError::NoSuchActivity))
    }
}

/// No plugin has a sound, so whoever calls one of these made the number up.
fn no_sound<T>() -> wasmtime::Result<T> {
    Err(wasmtime::Error::msg("there is no such sound"))
}

impl audio::HostSound for Plugin {
    fn id(&mut self, _sound: Resource<Sound>) -> wasmtime::Result<events::SoundId> {
        no_sound()
    }

    fn pause(&mut self, _sound: Resource<Sound>) -> wasmtime::Result<()> {
        no_sound()
    }

    fn resume(&mut self, _sound: Resource<Sound>) -> wasmtime::Result<()> {
        no_sound()
    }

    fn position(&mut self, _sound: Resource<Sound>) -> wasmtime::Result<u64> {
        no_sound()
    }

    async fn drop(&mut self, _sound: Resource<Sound>) -> wasmtime::Result<()> {
        no_sound()
    }
}

impl commands::Host for Plugin {
    async fn answer(
        &mut self,
        _command: CommandId,
        _answer: Result<Text, Text>,
    ) -> wasmtime::Result<bool> {
        Ok(false)
    }
}

impl chat::Host for Plugin {}

impl chat::HostWithStore<Plugin> for HasSelf<Plugin> {
    async fn post(
        _store: &Accessor<Plugin, Self>,
        _channel: ChannelId,
        _text: String,
    ) -> wasmtime::Result<Result<u64, PostError>> {
        Ok(Err(PostError::NoSuchChannel))
    }

    async fn delete(
        _store: &Accessor<Plugin, Self>,
        _message: u64,
    ) -> wasmtime::Result<Result<(), PostError>> {
        Ok(Err(PostError::NoSuchChannel))
    }
}

impl voice::Host for Plugin {}

impl voice::HostWithStore<Plugin> for HasSelf<Plugin> {
    fn listen(
        _store: Access<'_, Plugin, Self>,
        _activity: ActivityId,
    ) -> wasmtime::Result<Result<StreamReader<Heard>, ListenError>> {
        Ok(Err(ListenError::NotAllowed))
    }
}
