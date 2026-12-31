//! What runs plugins for real: the plugin host, the packages on disk and the
//! notes, behind [`Machine`].

use std::sync::Arc;

use parties_plugin_api::Manifest;
use parties_plugin_api::manifest::PluginId;
use parties_plugin_host::{
    Busy, Code, CompileError, End, HostError, HostOptions, Line, Patience, PluginHost, Run, Start,
    StartError,
};
use tokio::sync::{Mutex, OnceCell, mpsc, oneshot, watch};

use super::notes::Notes;
use super::pages::Book;
use super::party::Party;
use super::runs::{Fault, Machine, Running};
use super::store::{NotThePackage, PluginStore};
use super::{on_disk, on_disk_patiently};
use crate::net::command::{Command, HostAction};
use crate::plugins::{Ear, FailedBecause, Gauge, News, PartyClock, RunId, RunState, WantedRun};

/// The longest reason the compiler may give, in characters.
const MAX_REASON: usize = 200;

/// The plugin host of a server, started when the first plugin is wanted: a
/// server without one has no engine and none of its threads.
pub(super) struct Engine {
    pub options: HostOptions,
    pub patience: Patience,
    pub store: PluginStore,
    pub notes: Arc<Notes>,
    pub world: mpsc::Sender<Command>,
    pub clock: PartyClock,
    pub host: OnceCell<Arc<PluginHost>>,
    /// Whose turn it is to be compiled: the note names only one.
    pub turn: Arc<Mutex<()>>,
}

/// A compiled plugin with its manifest.
pub(super) struct Ready {
    code: Code,
    manifest: Manifest,
}

/// A plugin that runs.
pub(super) struct Live {
    run: Run,
    /// Its open pages.
    book: Arc<Book>,
    /// Whether it may ask the world.
    asks: watch::Sender<bool>,
}

impl Fault {
    /// One of the server that stays.
    fn lasting(reason: impl Into<String>) -> Self {
        Self {
            again: false,
            ..Self::passing(reason)
        }
    }

    /// One of the server that may be over the next time.
    fn passing(reason: impl Into<String>) -> Self {
        Self {
            reason: reason.into(),
            because: FailedBecause::Server,
            again: true,
        }
    }

    fn of_the_host(error: &HostError) -> Self {
        tracing::error!(%error, "the plugin host does not start");
        match error {
            HostError::Thread(_) => Self::passing("the plugin host does not start"),
            lasting => Self::lasting(lasting.to_string()),
        }
    }

    fn of_the_compiler(error: &CompileError) -> Self {
        let reason: String = error.to_string().chars().take(MAX_REASON).collect();
        Self {
            because: FailedBecause::Plugin,
            ..Self::lasting(reason)
        }
    }

    fn of_the_start(error: &StartError) -> Self {
        match error {
            StartError::Thread(error) => {
                tracing::error!(%error, "the thread of a plugin does not start");
                Self::passing("the thread of the plugin does not start")
            }
            StartError::Memory { .. } | StartError::OpenFiles => Self {
                because: FailedBecause::NoRoom,
                ..Self::passing(error.to_string())
            },
        }
    }
}

impl Engine {
    async fn host(&self) -> Result<Arc<PluginHost>, Fault> {
        let start = || async {
            let options = self.options.clone();
            let host = on_disk(move || PluginHost::new(&options)).await;
            match host {
                Some(Ok(host)) => Ok(Arc::new(host)),
                Some(Err(error)) => Err(Fault::of_the_host(&error)),
                None => Err(Fault::passing("the plugin host does not start")),
            }
        };
        self.host.get_or_try_init(start).await.cloned()
    }

    async fn tell(&self, act: HostAction) {
        // A world that has ended wants to know nothing.
        let _ = self.world.send(Command::Host { act }).await;
    }

    /// Whether it was written.
    async fn note(
        &self,
        write: impl Fn(&Notes) -> std::io::Result<()> + Send + Sync + 'static,
    ) -> bool {
        let notes = Arc::clone(&self.notes);
        let written = on_disk_patiently(move || write(&notes)).await;
        if let Some(Err(error)) = &written {
            tracing::error!(%error, "the server cannot write down anything about its plugins");
        }
        matches!(written, Some(Ok(())))
    }
}

/// Reads the package, and compiles it between two notes.
async fn compile(
    host: Arc<PluginHost>,
    store: PluginStore,
    notes: Arc<Notes>,
    plugin: PluginId,
    sha512: [u8; parties_proto::limits::CONTENT_HASH_LEN],
) -> Result<Ready, Fault> {
    let stopped = || Fault::passing("the server stopped half way");
    let id = plugin.clone();
    let read = on_disk(move || {
        let package = store.package(&id, &sha512)?;
        Ok((package.server().to_vec(), package.manifest().clone()))
    });
    let read: Result<_, NotThePackage> = read.await.ok_or_else(stopped)?;
    let (server, manifest) = read.map_err(|error| {
        tracing::error!(%plugin, %error, "the package of a plugin cannot be read");
        Fault::passing("its package cannot be read, and the log of the server says why")
    })?;
    let (writing, id) = (Arc::clone(&notes), plugin.clone());
    let written = on_disk_patiently(move || writing.preparing(&id, &sha512)).await;
    written.ok_or_else(stopped)?.map_err(|error| {
        tracing::error!(%plugin, %error, "the server cannot write down what it prepares");
        Fault::not_noted()
    })?;
    let code = host.compile(server).await;
    let id = plugin.clone();
    let written = on_disk_patiently(move || notes.prepared(&id, &sha512)).await;
    // While the note is there an end of the server is taken for its fault: the
    // plugin does not run with it, and is prepared again.
    written.ok_or_else(stopped)?.map_err(|error| {
        tracing::error!(%plugin, %error, "the server cannot write down what it prepared");
        Fault::not_noted()
    })?;
    let code = code.map_err(|error| Fault::of_the_compiler(&error))?;
    Ok(Ready { code, manifest })
}

impl Machine for Engine {
    type Code = Ready;
    type Run = Live;

    async fn prepare(&self, plugin: &PluginId, wanted: &WantedRun) -> Result<Ready, Fault> {
        let turn = Arc::clone(&self.turn).lock_owned().await;
        let host = self.host().await?;
        let (store, notes) = (self.store.clone(), Arc::clone(&self.notes));
        let compiling = compile(host, store, notes, plugin.clone(), wanted.sha512);
        // A task of its own: the compiler goes on with a plugin that was turned
        // off, and so the note has to stay until it is through.
        let compiling = tokio::spawn(async move {
            let ready = compiling.await;
            drop(turn);
            ready
        });
        let ready = compiling.await;
        ready.unwrap_or_else(|_| Err(Fault::passing("the server stopped half way")))
    }

    fn start(&self, plugin: &PluginId, wanted: &WantedRun, code: &Ready) -> Result<Live, Fault> {
        let host = self.host.get();
        let host = host.ok_or_else(|| Fault::passing("the plugin host does not run"))?;
        let (asks, may_ask) = watch::channel(false);
        let world = self.world.clone();
        let book = Arc::new(Book::new());
        let pages = Arc::clone(&book);
        let party = Party::new(plugin.clone(), wanted.id, world, self.clock, may_ask, pages);
        let mut start = Start::new(
            code.code.clone(),
            code.manifest.clone(),
            self.store.files(plugin),
            Arc::new(party),
        );
        start.log = Arc::clone(&wanted.log);
        start.deeds = Arc::clone(&wanted.deeds);
        start.patience = self.patience;
        let run = host.start(start);
        let run = run.map_err(|error| Fault::of_the_start(&error))?;
        Ok(Live { run, book, asks })
    }

    async fn report(&self, plugin: &PluginId, run: RunId, state: RunState) {
        let plugin = plugin.clone();
        let act: HostAction =
            Box::new(move |world, now| world.plugin_reported(&plugin, run, state, now));
        self.tell(act).await;
    }

    async fn remove(&self, plugin: &PluginId, keep_files: bool) -> bool {
        let (store, id) = (self.store.clone(), plugin.clone());
        let removed = on_disk_patiently(move || store.remove(&id, keep_files)).await;
        if let Some(Err(error)) = &removed {
            tracing::error!(%plugin, %error, "the files of a removed plugin are still there");
        }
        let is_gone = matches!(removed, Some(Ok(())));
        if is_gone {
            self.notes.removed(plugin);
        }
        is_gone
    }

    async fn removed(&self, plugin: &PluginId) -> bool {
        let plugin = plugin.clone();
        let (reply, recorded) = oneshot::channel();
        self.tell(Box::new(move |world, now| {
            let outcome = world.plugin_files_gone(&plugin, now);
            let _ = reply.send(outcome.storage_error.is_none());
            outcome
        }))
        .await;
        recorded.await.unwrap_or(false)
    }

    async fn note_running(&self, running: bool) -> Result<(), Fault> {
        if !self.notes.were_read() {
            return Err(Fault::lasting(
                "the server cannot read what it wrote down about its plugins, and its log says \
                 why: start the server again",
            ));
        }
        let noted = self.note(move |notes| notes.running(running)).await;
        noted.then_some(()).ok_or_else(Fault::not_noted)
    }

    async fn note_settled(&self) -> bool {
        self.note(Notes::found_is_settled).await
    }

    async fn note_stopping(&self, settled: bool) {
        self.note(move |notes| notes.stopping(settled)).await;
    }
}

/// Tells a run what happens. The book knows an activity and a page before the
/// plugin does, and forgets them after it.
fn tell(line: &Line, book: &Book, news: News) -> Result<(), Busy> {
    match news {
        News::Passed(passage) => line.passed(passage),
        News::Started(activity) => {
            let id = activity.id;
            book.begin(id);
            return line
                .activity_started(activity)
                .inspect_err(|_| book.end(id));
        }
        News::Ended(activity) => {
            line.activity_ended(activity);
            book.end(activity);
        }
        News::Command(command) => return line.command(command),
        News::Opened(view, ear) => {
            let id = view.id;
            book.open(&view, ear);
            return line.view_opened(view).inspect_err(|_| book.close(id));
        }
        // A page the plugin no longer has is closed, and its client was told
        // how much it may send.
        News::Said { view, member, data } => {
            return line.view_message(view, member, data).map_err(|_| Busy);
        }
        News::Asked(view, picture) => book.picture(view, picture),
        News::Closed(view) => {
            line.view_closed(view);
            book.close(view);
        }
    }
    Ok(())
}

impl Running for Live {
    async fn ended(&mut self) -> End {
        self.run.ended().await
    }

    fn stop(&self) {
        self.run.stop();
    }

    fn configured(&self) {
        self.run.configured();
    }

    fn state(&self) -> RunState {
        let (meter, line) = (self.run.meter(), self.run.line());
        let book = Arc::clone(&self.book);
        RunState::Running {
            gauge: Gauge::new(move || meter.read()),
            ear: Ear::new(move |news| tell(&line, &book, news)),
        }
    }

    fn let_ask(&self) {
        self.asks.send_replace(true);
    }
}

#[cfg(test)]
mod tests;
