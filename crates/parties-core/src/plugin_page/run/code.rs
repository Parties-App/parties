//! The compiled code of the pages, which all sessions share by its hash, and
//! the notes about it.

use core::convert::Infallible;
use core::pin::Pin;
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak, mpsc};

use parties_plugin_host::HostError;
use parties_plugin_host::client::{LoadError, PageCode, PageHost, PageHostOptions};
use parties_proto::bytes::Bytes;
use tokio::runtime::Handle;
use tokio::sync::{Mutex as AsyncMutex, OnceCell, watch};
use tokio::task::{JoinHandle, spawn_blocking};

use super::Hash;
use super::disk::Disk;
use super::notes::{Note, Notes};
use crate::limits::{MAX_WANTED_PAGE_CODES, PAGE_NOTES_TIMEOUT};
use crate::plugin_page::{CodeFault, CodeStage, PluginPageEnd};

/// How the host of the plugins is made, and how it compiles a code. A test has
/// another one, or less room for what is compiled.
pub(super) struct Makes {
    pub host: Arc<dyn Fn() -> Result<PageHost, HostError> + Send + Sync>,
    pub code: Arc<dyn Fn(Arc<PageHost>, Noted, Waits) -> CodeMade + Send + Sync>,
}

/// Says whether the compiler works on something else first.
pub(super) type Waits = watch::Sender<bool>;

pub(super) type CodeMade = Pin<Box<dyn Future<Output = Result<PageCode, LoadError>> + Send>>;

impl Default for Makes {
    fn default() -> Self {
        Self {
            host: Arc::new(|| PageHost::new(PageHostOptions::default())),
            code: Arc::new(|host, code, waits| {
                Box::pin(async move { host.load_telling(code, &waits).await })
            }),
        }
    }
}

/// The host of the plugins and what it compiled.
pub(super) struct Codes {
    host: OnceCell<Arc<PageHost>>,
    makes: Makes,
    runtime: Handle,
    disk: Disk,
    notes: Option<Arc<Notes>>,
    /// What is in use, and what is compiled for whoever waits for it.
    used: Mutex<HashMap<Hash, Weak<Ready>>>,
    /// What the person wants although Parties ended while it had it, the oldest
    /// first.
    wanted: Mutex<VecDeque<Hash>>,
    /// Says when the notes are away, from the end of Parties on and until
    /// somebody waits for it.
    ending: Mutex<Option<mpsc::Receiver<()>>>,
}

/// A code for all who have it or wait for it. It is compiled in a task of its
/// own: whoever goes takes nothing from the others.
struct Ready {
    compiling: Compiling,
    /// What came of it, once that is known. All who wait hear the same.
    came: OnceCell<Came>,
    /// The compiler works on something else first.
    waits: watch::Receiver<bool>,
}

type Came = Result<Compiled, PluginPageEnd>;

/// The task goes with the last who waits. What the compiler has by then it
/// keeps until it is done with it ([`Noted`]).
struct Compiling(AsyncMutex<JoinHandle<Came>>);

impl Drop for Compiling {
    fn drop(&mut self) {
        self.0.get_mut().abort();
    }
}

impl Ready {
    async fn came(&self) -> &Came {
        let came = || async {
            let mut compiling = self.compiling.0.lock().await;
            // It fails only with the runtime, or when it panicked.
            let came = (&mut *compiling).await;
            came.unwrap_or(Err(PluginPageEnd::OurFault))
        };
        self.came.get_or_init(came).await
    }

    /// The same, and has `say` say whether something else is compiled first.
    async fn came_telling(&self, say: impl Fn(bool)) -> &Came {
        let mut waits = self.waits.clone();
        let tells = async {
            while waits.changed().await.is_ok() {
                say(*waits.borrow_and_update());
            }
            core::future::pending::<Infallible>().await
        };
        tokio::select! {
            came = self.came() => came,
            never = tells => match never {},
        }
    }
}

struct Compiled {
    code: PageCode,
    /// It is there for as long as a page has the code.
    note: Option<Arc<Note>>,
    /// The note says that a page of it runs, or the disk had its time.
    opens: OnceCell<()>,
}

/// The code of a page.
pub(super) struct UsedCode {
    ready: Arc<Ready>,
    disk: Disk,
}

impl UsedCode {
    fn compiled(&self) -> Option<&Compiled> {
        self.ready.came.get()?.as_ref().ok()
    }

    /// The code, for a page that begins. It is there whenever this is. The note
    /// says before that a page runs.
    pub async fn opens(&self) -> Option<PageCode> {
        let compiled = self.compiled()?;
        let says = || async {
            if let Some(note) = compiled.note.clone() {
                self.disk.work(move || note.opens()).await;
            }
        };
        compiled.opens.get_or_init(says).await;
        Some(compiled.code.clone())
    }

    /// Lets go of it. The last one who has it takes the note away, and waits
    /// for that no longer than the disk may take.
    pub async fn release(self) {
        let Self { ready, disk } = self;
        let last = Arc::into_inner(ready).and_then(|ready| ready.came.into_inner());
        if let Some(Ok(compiled)) = last {
            let Compiled { code, note, .. } = compiled;
            // Its room is not for the disk to hold.
            drop(code);
            take_away(note, &disk).await;
        }
    }
}

/// Takes the note away if nobody else has it, as the compiler does that is
/// still at work.
async fn take_away(note: Option<Arc<Note>>, disk: &Disk) {
    if let Some(note) = note.and_then(Arc::into_inner) {
        disk.in_time(disk.later(move || note.take_away())).await;
    }
}

/// What the compiler is given. It has it until it is done, whether or not
/// anybody waits, and the note is there for as long.
pub(super) struct Noted {
    code: Bytes,
    _note: Option<Arc<Note>>,
}

impl AsRef<[u8]> for Noted {
    fn as_ref(&self) -> &[u8] {
        &self.code
    }
}

impl Codes {
    pub fn new(notes: Option<PathBuf>, runtime: Handle) -> Self {
        Self::with(notes, runtime, Makes::default())
    }

    pub fn with(notes: Option<PathBuf>, runtime: Handle, makes: Makes) -> Self {
        let disk = Disk::new(runtime.clone());
        let version = env!("CARGO_PKG_VERSION");
        let notes = notes.map(|dir| Arc::new(Notes::new(dir, version, disk.clone())));
        Self {
            host: OnceCell::new(),
            makes,
            runtime,
            disk,
            notes,
            used: Mutex::default(),
            wanted: Mutex::default(),
            ending: Mutex::default(),
        }
    }

    /// Takes all notes away, for Parties ends because somebody wants it to. Waits
    /// for nothing.
    pub fn will_end(&self) {
        // Held until it is known who takes them: whoever ends Parties from
        // another thread waits for the same.
        let mut ending = lock(&self.ending);
        let notes = self.notes.as_ref().map(|notes| notes.end());
        let Some(notes) = notes.filter(|notes| !notes.is_empty()) else {
            return;
        };
        let (done, is_done) = mpsc::channel::<()>();
        // The runtime may be ending, and its threads with it.
        let work = move || {
            notes.iter().for_each(|note| note.take_away());
            drop(done);
        };
        let thread = std::thread::Builder::new().name("page-notes".into());
        if let Err(error) = thread.spawn(work) {
            tracing::warn!(%error, "the notes about the pages of plugins stay");
            return;
        }
        *ending = Some(is_done);
    }

    /// The same, and waits for it, for no longer than the disk may take.
    pub fn end(&self) {
        self.will_end();
        let Some(is_done) = lock(&self.ending).take() else {
            return;
        };
        let ended = is_done.recv_timeout(PAGE_NOTES_TIMEOUT);
        if ended == Err(mpsc::RecvTimeoutError::Timeout) {
            tracing::warn!("the disk is too slow to take the notes about the pages away");
        }
    }

    /// The person wants this code although Parties ended while it had it. They
    /// are not asked again for as long as the engine is there.
    pub fn want(&self, code: Hash) {
        let mut wanted = lock(&self.wanted);
        wanted.retain(|one| *one != code);
        if wanted.len() >= MAX_WANTED_PAGE_CODES {
            wanted.pop_front();
        }
        wanted.push_back(code);
    }

    fn is_wanted(&self, code: &Hash) -> bool {
        lock(&self.wanted).contains(code)
    }

    /// What Parties did with this code when it ended, if the person has yet to
    /// say whether they want it all the same.
    pub async fn ended_with(&self, code: Hash) -> Option<CodeStage> {
        if self.is_wanted(&code) {
            return None;
        }
        let notes = Arc::clone(self.notes.as_ref()?);
        self.disk.work(move || notes.find(&code)).await.flatten()
    }

    /// Writes down that this code is made ready. What the clients before left
    /// about it goes when the person was asked.
    async fn write(&self, code: Hash) -> Option<Arc<Note>> {
        let notes = Arc::clone(self.notes.as_ref()?);
        let note = self.disk.work(move || notes.write(&code)).await.flatten();
        if note.is_some() {
            self.forget(code).await;
        }
        note
    }

    /// Takes away what was left about this code, if the person wants it.
    async fn forget(&self, code: Hash) {
        if let Some(notes) = self.notes.clone().filter(|_| self.is_wanted(&code)) {
            self.disk.work(move || notes.forget(&code)).await;
        }
    }

    pub async fn host(&self) -> Result<Arc<PageHost>, PluginPageEnd> {
        let make = || async {
            let makes = Arc::clone(&self.makes.host);
            let made = spawn_blocking(move || makes()).await;
            let made = made.map_err(|_| PluginPageEnd::OurFault)?;
            made.map(Arc::new).map_err(|error| {
                tracing::error!(%error, "no page of a plugin runs on this computer");
                PluginPageEnd::NotOnThisComputer
            })
        };
        self.host.get_or_try_init(make).await.map(Arc::clone)
    }

    /// The code with this hash, compiled now if nobody has it. Whoever waits for
    /// one that cannot be hears why together with the others, and whoever comes
    /// later has it tried again. `waits` is told whether the compiler works on
    /// something else first, when that changes.
    pub async fn load(
        self: &Arc<Self>,
        sha512: Hash,
        code: Bytes,
        waits: impl Fn(bool),
    ) -> Result<UsedCode, PluginPageEnd> {
        let ready = self.ready(sha512, code);
        if ready.came.initialized() {
            // Its own note is there already.
            self.forget(sha512).await;
        }
        if let Err(end) = ready.came_telling(waits).await {
            return Err(end.clone());
        }
        let disk = self.disk.clone();
        Ok(UsedCode { ready, disk })
    }

    async fn compile(&self, sha512: Hash, code: Bytes, waits: Waits) -> Came {
        // The host runs machine code as it is made, so the note comes first.
        let note = self.write(sha512).await;
        let noted = Noted {
            code,
            _note: note.clone(),
        };
        let compiled = async {
            let host = self.host().await?;
            let compiled = (self.makes.code)(host, noted, waits).await;
            compiled.map_err(|error| fault_of(&error).into())
        };
        match compiled.await {
            Ok(code) => Ok(Compiled {
                code,
                note,
                opens: OnceCell::new(),
            }),
            Err(end) => {
                take_away(note, &self.disk).await;
                Err(end)
            }
        }
    }

    /// The one there is, or one that is compiled from here on.
    fn ready(self: &Arc<Self>, sha512: Hash, code: Bytes) -> Arc<Ready> {
        let mut used = lock(&self.used);
        used.retain(|_, ready| ready.strong_count() > 0);
        let there = used.get(&sha512).and_then(Weak::upgrade);
        if let Some(ready) = there.filter(|ready| !matches!(ready.came.get(), Some(Err(_)))) {
            return ready;
        }
        let codes = Arc::clone(self);
        let (says, waits) = watch::channel(false);
        let compiling = async move { codes.compile(sha512, code, says).await };
        let compiling = self.runtime.spawn(compiling);
        let ready = Arc::new(Ready {
            compiling: Compiling(AsyncMutex::new(compiling)),
            came: OnceCell::new(),
            waits,
        });
        used.insert(sha512, Arc::downgrade(&ready));
        ready
    }
}

/// Plain data that is whole between two calls, after a panic too.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn fault_of(error: &LoadError) -> CodeFault {
    tracing::warn!(error = %words(error), "the code of a page of a plugin does not run");
    match error {
        LoadError::TooLarge | LoadError::Refused(_) => CodeFault::Refused,
        LoadError::Compile(_) => CodeFault::Unreadable,
        LoadError::TooSlow => CodeFault::TooSlow,
        LoadError::Busy => CodeFault::Busy,
        LoadError::NoRoom => CodeFault::NoRoom,
    }
}

/// For the log. Some of the words may be the plugin's: they are cut, and say
/// what is hidden in them.
pub(super) fn words(error: &impl ToString) -> String {
    let words = error.to_string();
    words
        .chars()
        .take(200)
        .flat_map(char::escape_debug)
        .collect()
}

#[cfg(test)]
pub(super) mod tests;
