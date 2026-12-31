//! `audio`: what a plugin plays into a voice channel.

use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Instant;

use wasmtime::StoreContextMut;
use wasmtime::component::{
    Access, HasSelf, Resource, Source, StreamConsumer, StreamReader, StreamResult,
};

use crate::bindings::server::parties::plugin::audio::{self, Layout, PlayError};
use crate::limits::MAX_SOUNDS_TOLD;
use crate::pause::Pause;
use crate::plugin::Plugin;
use crate::run::Shared;
use crate::sounds::{Position, Room, most_waiting};
use crate::world::{ActivityId, EndReason, NewSound, SoundEnd, SoundId};

/// A sound in the hands of the plugin, which may be over.
pub struct Sound {
    id: SoundId,
    position: Position,
}

impl audio::Host for Plugin {}

impl audio::HostWithStore<Plugin> for HasSelf<Plugin> {
    fn play(
        mut store: Access<'_, Plugin, Self>,
        activity: ActivityId,
        layout: Layout,
        mut samples: StreamReader<u8>,
    ) -> wasmtime::Result<Result<Resource<Sound>, PlayError>> {
        let sound = match store.get().start_sound(activity, layout) {
            Ok(sound) => sound,
            Err(error) => {
                samples.close(&mut store)?;
                return Ok(Err(error));
            }
        };
        let consumer = Samples {
            sound: sound.id,
            shared: Arc::clone(&store.get().shared),
            pause: Pause::default(),
        };
        samples.pipe(&mut store, consumer)?;
        Ok(Ok(store.get().table().push(sound)?))
    }
}

impl Plugin {
    /// Nothing else of the plugin runs meanwhile, but its activity may end.
    fn start_sound(&mut self, activity: ActivityId, layout: Layout) -> Result<Sound, PlayError> {
        if !self.capabilities.voice_play {
            return Err(PlayError::NoSuchActivity);
        }
        {
            let inbox = self.shared.inbox();
            if !inbox.stage.has(activity) {
                return Err(PlayError::NoSuchActivity);
            }
            // The plugin hears of the end of each. One that listens to nothing
            // would make a heap of them.
            let to_tell = inbox.sounds.len() + inbox.queues.sound_ends();
            if inbox.sounds.has(activity) || to_tell >= MAX_SOUNDS_TOLD {
                return Err(PlayError::Busy);
            }
        }
        let held = self.holding.hold(most_waiting(layout));
        let held = held.ok_or(PlayError::Busy)?;
        self.shared.tell_ended_sounds();
        self.last_sound += 1;
        let id = self.last_sound;
        self.shared.world.sound_started(NewSound {
            activity,
            id,
            layout,
        })?;
        let mut inbox = self.shared.inbox();
        if inbox.stage.has(activity) {
            let now = Instant::now();
            let position = inbox.sounds.start(activity, id, layout, held, now);
            return Ok(Sound { id, position });
        }
        drop(inbox);
        self.shared.world.sound_ended(SoundEnd {
            activity,
            sound: id,
            reason: EndReason::CutOff,
        });
        Err(PlayError::NoSuchActivity)
    }
}

impl audio::HostSound for Plugin {
    fn id(&mut self, sound: Resource<Sound>) -> wasmtime::Result<SoundId> {
        Ok(self.table().get(&sound)?.id)
    }

    fn pause(&mut self, sound: Resource<Sound>) -> wasmtime::Result<()> {
        let id = self.table().get(&sound)?.id;
        self.shared.inbox().sounds.pause(id);
        Ok(())
    }

    fn resume(&mut self, sound: Resource<Sound>) -> wasmtime::Result<()> {
        let id = self.table().get(&sound)?.id;
        self.shared.inbox().sounds.resume(id, Instant::now());
        self.shared.due.notify_one();
        Ok(())
    }

    fn position(&mut self, sound: Resource<Sound>) -> wasmtime::Result<u64> {
        Ok(self.table().get(&sound)?.position.ms())
    }

    async fn drop(&mut self, sound: Resource<Sound>) -> wasmtime::Result<()> {
        let id = self.table().delete(sound)?.id;
        self.shared.tell(|inbox, now| {
            if let Some(end) = inbox.sounds.stop(id) {
                inbox.queues.sound_ended(end, now);
            }
        });
        self.shared.tell_ended_sounds();
        Ok(())
    }
}

/// Takes what the plugin writes, as far as there is room.
struct Samples {
    sound: SoundId,
    shared: Arc<Shared>,
    pause: Pause,
}

impl<D> StreamConsumer<D> for Samples {
    type Item = u8;

    fn poll_consume(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        store: StoreContextMut<'_, D>,
        source: Source<'_, u8>,
        finish: bool,
    ) -> Poll<wasmtime::Result<StreamResult>> {
        let is_waiting = self.pause.poll(context).is_pending();
        let room = self.shared.inbox().sounds.room(self.sound, context.waker());
        let result = match room {
            Room::Over => StreamResult::Dropped,
            Room::Bytes(room) if !is_waiting => {
                let mut source = source.as_direct(store);
                let written = source.remaining();
                let taken = written.len().min(room);
                let bytes = &written[..taken];
                self.shared.inbox().sounds.write(self.sound, bytes);
                source.mark_read(taken);
                self.pause.after_step();
                self.shared.due.notify_one();
                StreamResult::Completed
            }
            _ if finish => StreamResult::Cancelled,
            _ => return Poll::Pending,
        };
        Poll::Ready(Ok(result))
    }
}

impl Drop for Samples {
    fn drop(&mut self) {
        self.shared.inbox().sounds.close(self.sound);
        self.shared.due.notify_one();
    }
}
