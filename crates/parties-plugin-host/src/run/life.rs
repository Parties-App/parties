//! A run from its first moment to its last, on its own thread.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use async_trait::async_trait;
use parties_plugin_api::manifest::{Capabilities, Setting};
use tokio::task::yield_now;
use tokio::time::sleep_until;
use wasmtime::component::StreamReader;
use wasmtime::{CallHook, CallHookHandler, Engine, Store, StoreContextMut, UpdateDeadline};
use wasmtime_wasi::I32Exit;

use super::{End, Failure, Patience, Shared};
use crate::engine;
use crate::events::Events;
use crate::files::{Disk, Folder, Part, Quota};
use crate::host::Code;
use crate::limits::MAX_FILES;
use crate::memory::Memory;
use crate::meter::{Metered, Share, Slice};
use crate::network::{AllNetwork, Outside, Reach};
use crate::open::Places;
use crate::plugin::Plugin;
use crate::sounds::Frame;
use crate::words;

/// All a run needs.
pub(super) struct Life {
    pub(super) engine: Engine,
    pub(super) code: Code,
    pub(super) settings: Vec<Setting>,
    pub(super) files: PathBuf,
    pub(super) disk: Arc<dyn Disk>,
    pub(super) disk_mb: u32,
    pub(super) disk_place: Part,
    pub(super) open_places: Places,
    pub(super) capabilities: Capabilities,
    pub(super) network: AllNetwork,
    pub(super) outside: Outside,
    pub(super) share: Share,
    pub(super) patience: Patience,
    pub(super) used: Arc<Memory>,
    pub(super) shared: Arc<Shared>,
}

/// How the code came back.
type Came = wasmtime::Result<Result<(), String>>;

impl Life {
    /// Runs the plugin. What it held is gone when this answers.
    pub(super) fn live(self) -> End {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .enable_io()
            .build();
        let Ok(runtime) = runtime else {
            return End::Failed(Failure::Host);
        };
        let shared = Arc::clone(&self.shared);
        let used = Arc::clone(&self.used);
        let mut end = runtime.block_on(self.run());
        drop(runtime);
        if let End::Failed(Failure::Trap(reason)) = &mut end {
            used.explain(reason);
            if used.was_refused() {
                end = End::Failed(Failure::Memory(std::mem::take(reason)));
            }
        }
        if let End::Failed(failure) = &end {
            shared.log.note_always(&failure.to_string());
        }
        end
    }

    async fn run(self) -> End {
        let quota = Quota {
            bytes: u64::from(self.disk_mb) * 1024 * 1024,
            entries: MAX_FILES,
        };
        let places = Arc::new(self.open_places);
        let folder = Folder::open(
            self.files.clone(),
            quota,
            self.disk_place,
            Arc::clone(&places),
            self.disk,
        );
        let folder = match folder {
            Ok(folder) => folder,
            Err(error) => return End::Failed(Failure::Folder(error.to_string())),
        };
        let shared = Arc::clone(&self.shared);
        let log = Arc::clone(&shared.log);
        let rules = self.capabilities.network.clone();
        let reach = Reach::new(rules, self.network, self.outside, places, log);
        let plugin = Plugin::new(
            &self.files,
            folder,
            reach,
            self.used,
            self.capabilities,
            self.settings,
            self.shared,
        );
        let plugin = match plugin {
            Ok(plugin) => plugin,
            Err(error) => return End::Failed(Failure::Folder(words::of(&error))),
        };
        let store = store(&self.engine, plugin, self.share.slice());
        let code = execute(store, self.code, Arc::clone(&shared));
        // In this order: code that never waits must not keep the others from
        // their turn.
        tokio::select! {
            biased;
            end = watch(&shared, self.patience) => end,
            end = keep_time(&shared) => end,
            end = show_status(&shared) => end,
            came = Metered::new(code, self.share) => ended(came),
        }
    }
}

fn store(engine: &Engine, plugin: Plugin, slice: Arc<Slice>) -> Store<Plugin> {
    let mut store = Store::new(engine, plugin);
    store.limiter(|plugin| &mut plugin.limiter);
    store.set_epoch_deadline(1);
    store.epoch_deadline_callback(|_| Ok(UpdateDeadline::Yield(1)));
    store.call_hook_async(Looks(slice));
    engine::bound(&mut store);
    store
}

/// Looks at the slice before the host or wasmtime does anything for the code.
///
/// Most functions a plugin can call are of WASI and not ours, so this is not
/// done in each of them but where all of them begin, with what wasmtime does
/// for streams, tasks, handles and memories. It comes before the arguments are
/// read, so that between two looks lies the work of one call.
///
/// A slice that ends in a loop comes by here too, on its way to wasmtime's own
/// look, and so gives the thread back twice, the second time for nothing.
struct Looks(Arc<Slice>);

#[async_trait]
impl CallHookHandler<Plugin> for Looks {
    async fn handle_call_event(
        &self,
        mut store: StoreContextMut<'_, Plugin>,
        event: CallHook,
    ) -> wasmtime::Result<()> {
        if matches!(event, CallHook::CallingHost) && self.0.is_over() {
            yield_now().await;
            // Or the code would give it back once more where it goes on.
            store.set_epoch_deadline(1);
        }
        Ok(())
    }
}

async fn execute(mut store: Store<Plugin>, code: Code, shared: Arc<Shared>) -> Came {
    let part = code.part.instantiate_async(&mut store).await?;
    let events = StreamReader::new(&mut store, Events { shared })?;
    store
        .run_concurrent(async |store| part.call_run(store, events).await)
        .await?
}

fn ended(came: Came) -> End {
    match came {
        Ok(Ok(())) => End::Finished,
        Ok(Err(reason)) => End::Failed(Failure::Error(words::cut(&reason))),
        Err(error) => match error.downcast_ref::<I32Exit>() {
            Some(I32Exit(0)) => End::Finished,
            Some(I32Exit(code)) => {
                let reason = format!("it ended itself with the number {code}");
                End::Failed(Failure::Error(reason))
            }
            None => End::Failed(Failure::Trap(words::of(&error))),
        },
    }
}

/// Ends when the plugin has kept others waiting for too long.
async fn watch(shared: &Shared, patience: Patience) -> End {
    loop {
        let changed = shared.changed.notified();
        let (stops, hangs) = {
            let inbox = shared.inbox();
            if inbox.abandoned {
                return End::CutOff;
            }
            let stops = inbox.stop_at.map(|asked| asked + patience.stopping);
            (stops, inbox.queues.hangs_at(patience.hanging))
        };
        let now = Instant::now();
        if stops.is_some_and(|at| at <= now) {
            return End::CutOff;
        }
        if hangs.is_some_and(|at| at <= now) {
            return End::Failed(Failure::Hanging);
        }
        wait(stops.into_iter().chain(hangs).min(), changed).await;
    }
}

/// Shows the status lines of the activities when their time has come.
async fn show_status(shared: &Shared) -> End {
    loop {
        let changed = shared.status.notified();
        let now = Instant::now();
        let due = shared.inbox().stage.due(now);
        for (activity, status) in due {
            shared.world.set_status(activity, status).await;
        }
        let next = shared.inbox().stage.next_status_at(now);
        wait(next, changed).await;
    }
}

/// Hands out the frames of the sounds when each is due, and says of a command
/// when it is too late for an answer.
async fn keep_time(shared: &Shared) -> End {
    loop {
        let changed = shared.due.notified();
        let now = Instant::now();
        let (frames, late) = shared.tell(|inbox, _| {
            let frames = inbox.sounds.due(now);
            for end in inbox.sounds.finished(now) {
                inbox.queues.sound_ended(end, now);
            }
            (frames, inbox.commands.expired(now))
        });
        for frame in frames {
            let Frame {
                activity,
                sound,
                samples,
            } = frame;
            shared.world.sound_frame(activity, sound, samples);
        }
        shared.tell_ended_sounds();
        for command in late {
            shared.world.command_answered(command, None);
        }
        let next = {
            let inbox = shared.inbox();
            let next = [inbox.sounds.next_at(), inbox.commands.next_at()];
            next.into_iter().flatten().min()
        };
        wait(next, changed).await;
    }
}

/// Waits until that time or until something changed.
async fn wait(until: Option<Instant>, changed: impl Future<Output = ()>) {
    let time = async {
        match until {
            Some(until) => sleep_until(until.into()).await,
            None => std::future::pending().await,
        }
    };
    tokio::select! {
        () = changed => {}
        () = time => {}
    }
}

#[cfg(test)]
mod tests;
