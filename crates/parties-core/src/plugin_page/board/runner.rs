//! The side of the board of what runs the page.

use super::*;
use crate::limits::MAX_WAITING_SOUNDS;
use crate::plugin_page::{PluginPageEnd, PluginSound, SoundOf};

impl Board {
    pub fn new(context: PageContext) -> Self {
        Self {
            plain: Mutex::new(Plain::stands_so(PluginPageState::Connecting)),
            to_drawer: Notify::new(),
            context: watch::Sender::new(context),
            is_stopped: watch::Sender::new(false),
        }
    }

    /// Where the page is shown, now and later.
    pub fn context(&self) -> watch::Receiver<PageContext> {
        self.context.subscribe()
    }

    /// Resolves once nobody wants the page any more.
    pub async fn stopped(&self) {
        // It never fails: the board has the sender.
        let _ = self
            .is_stopped
            .subscribe()
            .wait_for(|stopped| *stopped)
            .await;
    }

    /// Lays something down for whoever draws, who is woken if it is new. A page
    /// that is over stays as it is.
    pub fn say(&self, say: impl FnOnce(&mut Plain)) {
        let mut plain = self.plain();
        if matches!(plain.state, PluginPageState::Over(_)) {
            return;
        }
        say(&mut plain);
        if !plain.news.is_empty() || plain.newest.is_some() {
            self.to_drawer.notify_one();
        }
    }

    /// The page is over: what it had goes, and the first reason stays.
    pub fn end(&self, end: PluginPageEnd) {
        self.say(|plain| {
            *plain = Plain::stands_so(PluginPageState::Over(end));
        });
    }
}

impl Plain {
    /// Nothing but this, which nobody knows yet.
    fn stands_so(state: PluginPageState) -> Self {
        Self {
            state,
            // Whoever draws begins with a page of none.
            run: 1,
            newest: None,
            assets: None,
            given: BTreeMap::new(),
            members: Arc::default(),
            news: Fresh {
                state: true,
                ..Fresh::default()
            },
            acts: None,
        }
    }

    /// It stands so.
    pub fn stands(&mut self, state: PluginPageState) {
        self.news.state |= self.state != state;
        self.state = state;
    }

    /// The page that runs has drawn this, and is live.
    pub fn shows(&mut self, page: Arc<Page>, assets: &Arc<PluginAssets>, acts: Acts) {
        self.stands(PluginPageState::Open);
        let given = page.names().given;
        let is_named = |name: &str| given.contains(name);
        self.given.retain(|name, _| is_named(name));
        self.news.pictures.retain(|name| is_named(name));
        let had = self.assets.replace(Arc::clone(assets));
        self.news.packed |= match &had {
            Some(had) => !Arc::ptr_eq(had, assets) && (has_files(had) || has_files(assets)),
            None => has_files(assets),
        };
        self.acts = Some(acts);
        let run = self.run;
        self.newest = Some(Drawn { run, page });
    }

    /// Nothing runs. What was drawn stays, but nobody hears of what is done to
    /// it, and what it has yet to be heard of comes too late.
    pub fn halts(&mut self) {
        self.acts = None;
        self.run += 1;
        self.news.sounds.clear();
        self.stands(PluginPageState::Connecting);
    }

    /// There is no place for the pictures of the package beside those of the
    /// version that replaces it.
    pub fn forget_assets(&mut self) {
        let had = self.assets.take();
        self.news.packed |= had.is_some_and(|had| has_files(&had));
    }

    /// The page that runs names these members.
    pub fn names(&mut self, members: Arc<[PageMember]>) {
        self.news.members |= self.members != members;
        self.members = members;
    }

    /// The plugin gave this picture, or takes it back. `keep` is called when
    /// the one before is gone, whose room it may need.
    pub fn picture(&mut self, name: &str, keep: impl FnOnce() -> Option<Bytes>) {
        self.given.remove(name);
        if let Some(file) = keep() {
            self.given.insert(name.to_owned(), file);
        }
        self.news.pictures.insert(name.to_owned());
    }

    /// To be heard now, as long as this run of the page on `board` goes on. With
    /// so many waiting it is not worth it any more.
    pub fn sound(&mut self, name: &str, sound: PluginSound, board: &Arc<Board>) {
        if self.news.sounds.len() < MAX_WAITING_SOUNDS {
            let (board, run) = (Arc::downgrade(board), self.run);
            self.news.sounds.push_back(PageSound {
                name: name.to_owned(),
                sound,
                of: SoundOf { board, run },
            });
        }
    }
}

fn has_files(assets: &PluginAssets) -> bool {
    !assets.files.is_empty()
}

#[cfg(test)]
mod tests;
