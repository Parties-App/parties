//! What lies between whoever draws a page and what runs it: neither waits for
//! the other. Of each thing there is the newest, or a few.

#[cfg(feature = "run-plugins")]
mod runner;

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use parties_proto::bytes::Bytes;
use tokio::sync::{Notify, watch};

use super::drawing::{Action, Page, Picture};
use super::{PageContext, PageMember, PageSound, PluginPageNews, PluginPageState};
use crate::parts::PluginAssets;

/// Gives the page that runs what a person did, and says whether it hears of it.
/// The bound is there, so there is none here.
pub(super) type Acts = Box<dyn Fn(Action) -> bool + Send + Sync>;

/// See the module.
pub(super) struct Board {
    plain: Mutex<Plain>,
    /// There is something for whoever draws.
    to_drawer: Notify,
    /// Where the page is shown now.
    context: watch::Sender<PageContext>,
    /// Nobody wants the page any more.
    is_stopped: watch::Sender<bool>,
}

/// What lies on it.
pub(super) struct Plain {
    state: PluginPageState,
    /// The number of the run that draws, or draws next.
    run: u64,
    /// The newest page, if it was not taken yet.
    newest: Option<Drawn>,
    /// The pictures of the package the newest page is of.
    assets: Option<Arc<PluginAssets>>,
    /// The pictures its plugin gave, of those the newest page names.
    given: BTreeMap<String, Bytes>,
    members: Arc<[PageMember]>,
    /// What is new beside the page.
    news: Fresh,
    /// To the page that is live.
    acts: Option<Acts>,
}

/// A page, and which run has drawn it.
pub(super) struct Drawn {
    pub run: u64,
    pub page: Arc<Page>,
}

/// What was not taken yet.
#[derive(Default)]
struct Fresh {
    state: bool,
    members: bool,
    /// The pictures of the package.
    packed: bool,
    /// Of the pictures the newest page names, so no more than it can.
    pictures: BTreeSet<String>,
    sounds: VecDeque<PageSound>,
}

impl Fresh {
    fn is_empty(&self) -> bool {
        !self.state
            && !self.members
            && !self.packed
            && self.pictures.is_empty()
            && self.sounds.is_empty()
    }
}

impl Board {
    pub fn state(&self) -> PluginPageState {
        self.plain().state.clone()
    }

    pub fn members(&self) -> Arc<[PageMember]> {
        Arc::clone(&self.plain().members)
    }

    pub fn picture(&self, picture: &Picture) -> Option<Bytes> {
        let plain = self.plain();
        match picture {
            Picture::Packed(name) => plain.assets.as_ref()?.files.get(name).cloned(),
            Picture::Given(name) => plain.given.get(name).cloned(),
        }
    }

    /// Somebody did this to a page of this run.
    pub fn act(&self, run: u64, action: Action) -> bool {
        let plain = self.plain();
        plain.acts_of(run).is_some_and(|act| act(action))
    }

    /// Whether a page of this run is live.
    pub fn is_live(&self, run: u64) -> bool {
        self.plain().acts_of(run).is_some()
    }

    /// Whether this run goes on and somebody wants the page.
    pub fn is_running(&self, run: u64) -> bool {
        let plain = self.plain();
        let is_over = matches!(plain.state, PluginPageState::Over(_));
        plain.run == run && !is_over && !*self.is_stopped.borrow()
    }

    /// What is new, and the newest page. `None` once the end was taken.
    pub async fn news(&self) -> Option<(PluginPageNews, Option<Drawn>)> {
        loop {
            {
                let mut plain = self.plain();
                if !plain.news.is_empty() || plain.newest.is_some() {
                    return Some(take(&mut plain));
                }
                if matches!(plain.state, PluginPageState::Over(_)) {
                    return None;
                }
            }
            // What is said from here on is remembered there.
            self.to_drawer.notified().await;
        }
    }

    pub fn set_context(&self, context: PageContext) {
        self.context.send_replace(context);
    }

    pub fn stop(&self) {
        self.is_stopped.send_replace(true);
    }

    /// Resolves once the page is over.
    pub async fn over(&self) {
        while !matches!(self.state(), PluginPageState::Over(_)) {
            self.to_drawer.notified().await;
        }
    }

    /// Plain data that is whole between two calls, after a panic too.
    fn plain(&self) -> MutexGuard<'_, Plain> {
        self.plain.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Plain {
    fn acts_of(&self, run: u64) -> Option<&Acts> {
        self.acts.as_ref().filter(|_| self.run == run)
    }
}

fn take(plain: &mut Plain) -> (PluginPageNews, Option<Drawn>) {
    let Fresh {
        state,
        members,
        packed,
        pictures,
        sounds,
    } = core::mem::take(&mut plain.news);
    let news = PluginPageNews {
        state: state.then(|| plain.state.clone()),
        page: None,
        before: None,
        packed,
        pictures: pictures.into_iter().collect(),
        members,
        sounds: sounds.into(),
    };
    (news, plain.newest.take())
}
