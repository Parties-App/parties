//! The compiled code of the pages, which all sessions share by its hash, and
//! the notes about it.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError, Weak};

use parties_plugin_host::client::{LoadError, PageCode, PageHost, PageHostOptions};
use parties_proto::bytes::Bytes;
use tokio::sync::OnceCell;
use tokio::task::spawn_blocking;
use tokio::time::timeout;

use super::Hash;
use super::notes::{Note, Notes};
use crate::limits::PAGE_NOTES_TIMEOUT;
use crate::plugin_page::{CodeFault, PluginPageEnd};

/// The host of the plugins and what it compiled.
pub(super) struct Codes {
    host: OnceCell<Arc<PageHost>>,
    notes: Option<Arc<Notes>>,
    /// What is in use. Whoever compiles it is waited for by the others.
    used: Mutex<HashMap<Hash, Weak<Ready>>>,
}

/// A code, once it is compiled.
type Ready = OnceCell<Compiled>;

struct Compiled {
    code: PageCode,
    /// It is there for as long as a page has the code.
    _note: Option<Arc<Note>>,
}

/// The code of a page. The last one who has it takes the note away.
pub(super) struct UsedCode(Arc<Ready>);

impl UsedCode {
    /// The code, for a page that begins. It is there whenever this is.
    pub fn get(&self) -> Option<PageCode> {
        self.0.get().map(|compiled| compiled.code.clone())
    }

    /// Lets go of it where the disk holds up nobody.
    pub async fn release(self) {
        // The runtime ends when this fails, and then it is dropped as well.
        let _ = spawn_blocking(move || drop(self)).await;
    }
}

/// What the compiler is given. It has it until it is done, whether or not
/// anybody waits, and the note is there for as long.
struct Noted {
    code: Bytes,
    _note: Option<Arc<Note>>,
}

impl AsRef<[u8]> for Noted {
    fn as_ref(&self) -> &[u8] {
        &self.code
    }
}

impl Codes {
    pub fn new(notes: Option<PathBuf>) -> Self {
        let notes = notes.map(|dir| Arc::new(Notes::new(dir, env!("CARGO_PKG_VERSION"))));
        Self {
            host: OnceCell::new(),
            notes,
            used: Mutex::default(),
        }
    }

    pub fn end(&self) {
        if let Some(notes) = &self.notes {
            notes.end();
        }
    }

    /// Whether Parties ended while it had this code.
    pub async fn is_suspect(&self, code: Hash) -> bool {
        let found = self.on_disk(move |notes| notes.is_found(&code)).await;
        found.unwrap_or(false)
    }

    /// The person wants this code all the same.
    pub async fn trust(&self, code: Hash) {
        self.on_disk(move |notes| notes.forget(&code)).await;
    }

    /// `None` without a folder, and when the disk takes too long.
    async fn on_disk<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Notes) -> T + Send + 'static,
    ) -> Option<T> {
        let notes = Arc::clone(self.notes.as_ref()?);
        let work = spawn_blocking(move || work(&notes));
        let Ok(done) = timeout(PAGE_NOTES_TIMEOUT, work).await else {
            tracing::warn!("the disk is too slow for the notes about the pages of plugins");
            return None;
        };
        done.ok()
    }

    pub async fn host(&self) -> Result<Arc<PageHost>, PluginPageEnd> {
        let make = || async {
            let made = spawn_blocking(|| PageHost::new(PageHostOptions::default())).await;
            let made = made.map_err(|_| PluginPageEnd::OurFault)?;
            made.map(Arc::new).map_err(|error| {
                tracing::error!(%error, "no page of a plugin runs on this computer");
                PluginPageEnd::NotOnThisComputer
            })
        };
        self.host.get_or_try_init(make).await.map(Arc::clone)
    }

    /// The code with this hash, compiled now if nobody has it.
    pub async fn load(&self, sha512: Hash, code: Bytes) -> Result<UsedCode, PluginPageEnd> {
        let host = self.host().await?;
        let ready = self.ready(sha512);
        let compile = || async {
            let note = self.on_disk(move |notes| notes.write(&sha512)).await;
            let note = note.flatten();
            let noted = Noted {
                code,
                _note: note.clone(),
            };
            let code = host.load(noted).await.map_err(|error| fault_of(&error))?;
            Ok::<_, PluginPageEnd>(Compiled { code, _note: note })
        };
        ready.get_or_try_init(compile).await?;
        Ok(UsedCode(ready))
    }

    fn ready(&self, sha512: Hash) -> Arc<Ready> {
        let mut used = self.used.lock().unwrap_or_else(PoisonError::into_inner);
        used.retain(|_, ready| ready.strong_count() > 0);
        if let Some(ready) = used.get(&sha512).and_then(Weak::upgrade) {
            return ready;
        }
        let ready = Arc::new(Ready::new());
        used.insert(sha512, Arc::downgrade(&ready));
        ready
    }

    #[cfg(test)]
    pub fn in_use(&self) -> usize {
        let used = self.used.lock().unwrap_or_else(PoisonError::into_inner);
        used.values()
            .filter(|ready| ready.strong_count() > 0)
            .count()
    }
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
mod tests {
    use super::*;

    /// Which of them the user may try again is for whoever draws to say, so
    /// none may be taken for another.
    #[test]
    fn every_fault_of_a_code_is_told_apart() {
        let faults = [
            (LoadError::TooLarge, CodeFault::Refused),
            (LoadError::TooSlow, CodeFault::TooSlow),
            (LoadError::Busy, CodeFault::Busy),
            (LoadError::NoRoom, CodeFault::NoRoom),
        ];
        for (error, fault) in faults {
            assert_eq!(fault_of(&error), fault);
        }
    }

    #[test]
    fn the_words_of_a_plugin_are_cut_and_show_what_they_hide() {
        assert_eq!(words(&"a\nb\u{202e}c"), "a\\nb\\u{202e}c");
        assert_eq!(words(&"x".repeat(1000)).len(), 200);
    }
}
