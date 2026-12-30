//! One run of a plugin (docs/architecture/21-plugins.md, section 4.1).
//!
//! It has a thread of its own, so that whatever the plugin does holds up
//! nobody else, and ends on that thread. When [`Run::ended`] answers, nothing
//! of the plugin runs or can say anything any more. What may be left for a
//! while are threads that wait for the system: for a name, and on Windows for
//! the other side of a connection that may still take what was sent.

mod life;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::task::Waker;
use std::time::{Duration, Instant};

use parties_plugin_api::Manifest;
use tokio::sync::{Notify, oneshot};

use crate::commands::Commands;
use crate::files::{Disk, SystemDisk};
use crate::host::{Code, PluginHost};
use crate::limits::{HANGING, STOPPING};
use crate::log::Log;
use crate::memory::Memory;
use crate::network::Outside;
use crate::posts::Posts;
use crate::queues::{Busy, PageError, Queues};
use crate::sounds::Sounds;
use crate::stage::Stage;
use crate::usage::Meter;
use crate::world::{
    Activity, ActivityId, ChatMessage, Command, MemberId, Passage, View, ViewId, ViewMessage, World,
};

/// How long a plugin may keep others waiting. The server has the values of
/// the document; tests have shorter ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Patience {
    /// It takes nothing for this long while something waits.
    pub hanging: Duration,
    /// It goes on for this long after `stopping`.
    pub stopping: Duration,
}

impl Default for Patience {
    fn default() -> Self {
        Self {
            hanging: HANGING,
            stopping: STOPPING,
        }
    }
}

/// What a run begins with.
pub struct Start {
    /// The compiled server part.
    pub code: Code,
    /// The manifest of the same package.
    pub manifest: Manifest,
    /// The folder of the plugin. Nobody else may write there.
    pub files: PathBuf,
    /// The disk that folder is on.
    pub disk: Arc<dyn Disk>,
    /// Where it learns about the network.
    pub outside: Outside,
    /// The log of the plugin, which goes on over its runs.
    pub log: Arc<Log>,
    /// How much it wrote into the chat lately, which goes on in the same way.
    pub posts: Arc<Posts>,
    /// The server.
    pub world: Arc<dyn World>,
    /// The activities that were there before, with `resumed`.
    pub activities: Vec<Activity>,
    /// How long it may keep others waiting.
    pub patience: Patience,
}

impl Start {
    /// A run with nothing special about it.
    #[must_use]
    pub fn new(code: Code, manifest: Manifest, files: PathBuf, world: Arc<dyn World>) -> Self {
        Self {
            code,
            manifest,
            files,
            disk: Arc::new(SystemDisk),
            outside: Outside::default(),
            log: Arc::default(),
            posts: Arc::default(),
            world,
            activities: Vec::new(),
            patience: Patience::default(),
        }
    }
}

/// Why a plugin is not started.
#[derive(Debug, thiserror::Error)]
pub enum StartError {
    /// It does not fit beside those that run.
    #[error("the plugin needs {needed} MiB of memory, and {free} MiB are left for plugins")]
    Memory {
        /// What its manifest asks for.
        needed: u64,
        /// What the others left.
        free: u64,
    },
    /// The others have too many files open.
    #[error("the plugins that run take all the files the server leaves open for plugins")]
    OpenFiles,
    /// The system gives it no thread.
    #[error("the thread of the plugin does not start: {0}")]
    Thread(#[from] std::io::Error),
}

/// How a run ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum End {
    /// The plugin came to its end by itself, after `stopping` or without it.
    Finished,
    /// It went on after `stopping` for longer than it may, and was ended.
    CutOff,
    /// It failed. If it is still wanted, [`Restarts`](crate::Restarts) says
    /// when to start it again.
    Failed(Failure),
}

/// What went wrong, for the owner of the party.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Failure {
    /// The plugin gave an error of its own.
    #[error("the plugin gave up: {0}")]
    Error(String),
    /// Its code broke off, or it broke a rule.
    #[error("the plugin broke off: {0}")]
    Trap(String),
    /// It took nothing while something waited.
    #[error("the plugin does not answer")]
    Hanging,
    /// Its folder cannot be used.
    #[error("the folder of the plugin cannot be used: {0}")]
    Folder(String),
    /// Something is wrong with the host and not with the plugin.
    #[error("a fault of the server itself ended the plugin")]
    Host,
}

/// What a run shares with those who tell it something.
pub(crate) struct Shared {
    inbox: Mutex<Inbox>,
    /// Something waits, or the run is to end.
    changed: Notify,
    /// A status line is to be shown.
    pub(crate) status: Notify,
    /// A sound or a command waits for its time.
    pub(crate) due: Notify,
    pub(crate) log: Arc<Log>,
    pub(crate) posts: Arc<Posts>,
    pub(crate) world: Arc<dyn World>,
}

/// What waits for the plugin, and what it shows. The server tells it something
/// from any of its threads while the plugin takes it on its own; each holds the
/// lock for a few steps in memory and never while it waits.
pub(crate) struct Inbox {
    pub(crate) queues: Queues,
    pub(crate) stage: Stage,
    pub(crate) sounds: Sounds,
    pub(crate) commands: Commands,
    /// Wakes the plugin while it waits for events.
    pub(crate) reader: Option<Waker>,
    stop_at: Option<Instant>,
    /// Nobody holds the run any more.
    abandoned: bool,
}

impl Shared {
    pub(crate) fn inbox(&self) -> MutexGuard<'_, Inbox> {
        self.inbox.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn tell<T>(&self, tell: impl FnOnce(&mut Inbox, Instant) -> T) -> T {
        let mut inbox = self.inbox();
        let answer = tell(&mut inbox, Instant::now());
        let reader = if inbox.queues.waits() || inbox.queues.is_over() {
            inbox.reader.take()
        } else {
            None
        };
        drop(inbox);
        self.changed.notify_one();
        if let Some(reader) = reader {
            reader.wake();
        }
        answer
    }
}

impl Shared {
    /// Tells the server which sounds are over.
    pub(crate) fn tell_ended_sounds(&self) {
        let over = self.inbox().sounds.over();
        for end in over {
            self.world.sound_ended(end);
        }
    }

    /// The run is over: its sounds are, and nobody answers its commands.
    fn close(&self) {
        let commands = {
            let mut inbox = self.inbox();
            inbox.sounds.cut_off_all();
            inbox.commands.close()
        };
        // Whatever ended the run may be found here again, and one command more
        // or less is none of the others' fault.
        let _ = catch_unwind(AssertUnwindSafe(|| self.tell_ended_sounds()));
        for command in commands {
            let tell = || self.world.command_answered(command, None);
            let _ = catch_unwind(AssertUnwindSafe(tell));
        }
    }
}

/// A plugin that runs. Dropping it ends the plugin at once.
pub struct Run {
    shared: Arc<Shared>,
    end: oneshot::Receiver<End>,
    /// The answer of `end`, which gives it once.
    ended: Option<End>,
    meter: Meter,
}

impl PluginHost {
    /// Starts a plugin.
    ///
    /// # Errors
    ///
    /// When there is no memory left for it, no open files or no thread. Whatever goes wrong
    /// later is told by [`Run::ended`].
    pub fn start(&self, start: Start) -> Result<Run, StartError> {
        let limits = start.manifest.limits;
        let needed = u64::from(limits.memory_mb);
        let bytes = needed * 1024 * 1024;
        let reserved = self.reserve_memory(bytes);
        let memory = reserved.ok_or_else(|| StartError::Memory {
            needed,
            free: self.free_memory() / (1024 * 1024),
        })?;
        let connections = usize::try_from(limits.connections).unwrap_or(usize::MAX);
        let open_places = self.open_places(connections);
        let open_places = open_places.ok_or(StartError::OpenFiles)?;
        let used = Arc::new(Memory::new(usize::try_from(bytes).unwrap_or(usize::MAX)));
        let now = Instant::now();
        let mut stage = Stage::new(Arc::clone(&used), now);
        let mut activities = start.activities;
        activities.retain(|activity| stage.start(activity.id));
        let shared = Arc::new(Shared {
            inbox: Mutex::new(Inbox {
                queues: Queues::new(activities, now),
                stage,
                sounds: Sounds::default(),
                commands: Commands::default(),
                reader: None,
                stop_at: None,
                abandoned: false,
            }),
            changed: Notify::new(),
            status: Notify::new(),
            due: Notify::new(),
            log: start.log,
            posts: start.posts,
            world: start.world,
        });
        let (disk_place, share) = (self.disk_place(), self.share(limits.processor_percent));
        let meter = Meter {
            memory: Arc::clone(&used),
            disk: disk_place.shown(),
            disk_limit: u64::from(limits.disk_mb) * 1024 * 1024,
            processor: share.0.ran(),
            since: now,
        };
        let (sender, end) = oneshot::channel();
        let life = life::Life {
            engine: self.engine.clone(),
            code: start.code,
            settings: start.manifest.settings,
            files: start.files,
            disk: start.disk,
            disk_mb: limits.disk_mb,
            disk_place,
            open_places,
            capabilities: start.manifest.capabilities,
            network: self.network.clone(),
            outside: start.outside,
            share,
            patience: start.patience,
            used,
            shared: Arc::clone(&shared),
        };
        let ending = Arc::clone(&shared);
        std::thread::Builder::new()
            .name("plugin".into())
            .spawn(move || {
                // A fault of ours that a plugin finds ends the plugin and not
                // the server, whose other threads go on.
                let end = catch_unwind(AssertUnwindSafe(|| life.live()));
                let end = end.unwrap_or_else(|_| {
                    ending.log.note_always(&Failure::Host.to_string());
                    End::Failed(Failure::Host)
                });
                ending.close();
                // Whoever hears of the end is to find nothing of the run.
                drop((ending, memory));
                // Nobody may want to know.
                let _ = sender.send(end);
            })?;
        Ok(Run {
            shared,
            end,
            ended: None,
            meter,
        })
    }
}

impl Run {
    /// Waits until the plugin has ended and let go of everything. On Windows its
    /// connections may outlast it by some ten seconds.
    /// The answer stays the same however often it is asked for.
    pub async fn ended(&mut self) -> End {
        if let Some(end) = &self.ended {
            return end.clone();
        }
        let end = (&mut self.end).await;
        let end = end.unwrap_or(End::Failed(Failure::Host));
        self.ended.insert(end).clone()
    }

    /// What the plugin takes of the machine, also after it has ended.
    #[must_use]
    pub fn meter(&self) -> Meter {
        self.meter.clone()
    }

    /// Asks the plugin to end: it hears `stopping`, before whatever else
    /// waits, and has five seconds.
    pub fn stop(&self) {
        self.shared.tell(|inbox, now| {
            inbox.queues.stop(now);
            inbox.stop_at.get_or_insert(now);
        });
    }

    /// The settings were changed.
    pub fn configured(&self) {
        self.shared.tell(|inbox, now| inbox.queues.configured(now));
    }

    /// An activity began.
    ///
    /// # Errors
    ///
    /// When there are 64 already, or one has this number.
    pub fn activity_started(&self, activity: Activity) -> Result<(), Busy> {
        self.shared.tell(|inbox, now| {
            if !inbox.stage.start(activity.id) {
                return Err(Busy);
            }
            inbox.queues.activity_started(activity, now);
            Ok(())
        })
    }

    /// An activity is over. Its pages close with it, and its sound ends.
    pub fn activity_ended(&self, activity: ActivityId) {
        self.shared.tell(|inbox, now| {
            let Some(views) = inbox.stage.end(activity) else {
                return;
            };
            for view in views {
                inbox.queues.view_closed(view, now);
            }
            if let Some(end) = inbox.sounds.cut_off(activity) {
                inbox.queues.sound_ended(end, now);
            }
            inbox.queues.activity_ended(activity, now);
        });
        self.shared.due.notify_one();
    }

    /// A member opens a page.
    ///
    /// # Errors
    ///
    /// When too much waits for the plugin, too many pages are open, or the
    /// activity is over.
    pub fn view_opened(&self, view: View) -> Result<(), Busy> {
        self.shared.tell(|inbox, now| {
            if !inbox.stage.has(view.activity) {
                return Err(Busy);
            }
            let (id, activity) = (view.id, view.activity);
            inbox.queues.view_opened(view, now)?;
            inbox.stage.open(id, activity);
            Ok(())
        })
    }

    /// A page is closed. What it sent before is still told.
    pub fn view_closed(&self, view: ViewId) {
        self.shared.tell(|inbox, now| {
            inbox.stage.close(view);
            inbox.queues.view_closed(view, now);
        });
    }

    /// A page sent something, for a member of whom the server knows that it is
    /// theirs.
    ///
    /// # Errors
    ///
    /// When the page is not open, or its client does not keep to what it was
    /// told. Then the server closes the page.
    pub fn view_message(
        &self,
        view: ViewId,
        member: MemberId,
        data: Vec<u8>,
    ) -> Result<(), PageError> {
        self.shared.tell(|inbox, now| {
            let activity = inbox.stage.activity_of(view).ok_or(PageError::Closed)?;
            let message = ViewMessage {
                view,
                activity,
                member,
                data,
            };
            inbox.queues.message(message, now)
        })
    }

    /// For whoever knows who comes into the voice channels and leaves them.
    #[must_use]
    pub fn rooms(&self) -> Rooms {
        Rooms(Arc::downgrade(&self.shared))
    }

    /// Somebody gave a command of the plugin. What became of it is told with
    /// [`World::command_answered`], in ten seconds or little more.
    ///
    /// # Errors
    ///
    /// When too much waits for the plugin, too many commands have no answer,
    /// one of them has this number, or the plugin has ended.
    pub fn command(&self, command: Command) -> Result<(), Busy> {
        self.shared.tell(|inbox, now| {
            let id = command.id;
            inbox.commands.check(id)?;
            inbox.queues.command(command, now)?;
            inbox.commands.begin(id, now);
            Ok(())
        })?;
        self.shared.due.notify_one();
        Ok(())
    }

    /// Somebody wrote in a channel the plugin may read. It is left out when
    /// too much waits, and the log says so.
    pub fn chat_message(&self, message: ChatMessage) {
        self.shared
            .tell(|inbox, now| inbox.queues.chat_message(message, now));
    }
}

/// Tells a plugin who comes into its voice channels and leaves them. It keeps
/// nothing of a run that is over.
#[derive(Clone)]
pub struct Rooms(Weak<Shared>);

impl Rooms {
    /// Somebody came or went, in a channel the plugin is on for. This does not
    /// wait for the plugin: more than it has room for is kept as where each is
    /// now ([`MAX_EVENTS`](crate::limits::MAX_EVENTS)), and beyond
    /// [`MAX_LATE_PEOPLE`](crate::limits::MAX_LATE_PEOPLE) it is told to ask
    /// who is where.
    pub fn passed(&self, passage: Passage) {
        if let Some(shared) = self.0.upgrade() {
            shared.tell(|inbox, now| inbox.queues.passed(passage, now));
        }
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        self.shared.tell(|inbox, _| inbox.abandoned = true);
    }
}
