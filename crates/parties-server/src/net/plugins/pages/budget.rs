//! What all pages of the server hold together, whatever their plugins. A
//! server with little memory has to stay up when every page is slow at once.
//!
//! A page takes from it before it keeps something. When there is not enough,
//! pages give up what they have until there is: those of the plugin of which
//! most is held, and of them the one that holds most. So no plugin costs
//! another one its pages, however many it has.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use parties_plugin_api::manifest::PluginId;

use super::page::Page;

/// So many bytes for all pages.
#[derive(Debug)]
pub(super) struct Budget {
    most: usize,
    holding: Mutex<Holding>,
}

#[derive(Debug, Default)]
struct Holding {
    /// Everything that counts, also of pages that are gone.
    total: usize,
    next: u64,
    pages: BTreeMap<u64, Holder>,
    /// What counts for each plugin, also of pages that are gone. A page that
    /// nobody told its plugin yet has nothing.
    plugins: BTreeMap<Whose, usize>,
}

type Whose = Option<Arc<PluginId>>;

#[derive(Debug)]
struct Holder {
    page: Weak<Page>,
    plugin: Whose,
    /// What there will be again when this page gives up what it has.
    len: usize,
}

/// The place of one page in the budget.
#[derive(Debug)]
pub(super) struct Share {
    budget: Arc<Budget>,
    page: u64,
}

/// Something that counts until this is dropped.
#[derive(Debug)]
pub(super) struct Held {
    budget: Arc<Budget>,
    /// Whose it is. None: no page can give it up any more.
    page: Option<u64>,
    plugin: Whose,
    len: usize,
}

impl Budget {
    pub fn new(most: usize) -> Self {
        Self {
            most,
            holding: Mutex::default(),
        }
    }

    /// No page is asked for anything while this is held: it gives back here.
    fn holding(&self) -> MutexGuard<'_, Holding> {
        self.holding.lock().unwrap_or_else(PoisonError::into_inner)
    }

    #[cfg(test)]
    pub fn total(&self) -> usize {
        self.holding().total
    }
}

/// Who can give something up.
enum Fullest {
    Page(Arc<Page>),
    /// One that is being dropped, and with it what it has.
    Going,
    Nobody,
}

impl Holding {
    /// Counts this for a page, and says of which plugin that is.
    fn take(&mut self, page: u64, len: usize) -> Whose {
        self.total += len;
        let holder = self.pages.get_mut(&page);
        let plugin = holder.and_then(|holder| {
            holder.len += len;
            holder.plugin.clone()
        });
        *self.plugins.entry(plugin.clone()).or_default() += len;
        plugin
    }

    fn give_back(&mut self, plugin: &Whose, len: usize) {
        self.total -= len;
        if let Some(of_plugin) = self.plugins.get_mut(plugin) {
            *of_plugin -= len;
            if *of_plugin == 0 {
                self.plugins.remove(plugin);
            }
        }
    }

    fn leave(&mut self, page: Option<u64>, len: usize) {
        if let Some(holder) = page.and_then(|page| self.pages.get_mut(&page)) {
            holder.len -= len;
        }
    }

    fn fullest(&self) -> Fullest {
        let holds = |holder: &&Holder| holder.len > 0;
        let fullest = self.pages.values().filter(holds);
        let of_plugin = |holder: &Holder| self.plugins.get(&holder.plugin).copied();
        match fullest.max_by_key(|holder| (of_plugin(holder), holder.len)) {
            Some(holder) => holder.page.upgrade().map_or(Fullest::Going, Fullest::Page),
            None => Fullest::Nobody,
        }
    }
}

impl Share {
    pub fn new(budget: &Arc<Budget>, page: Weak<Page>) -> Self {
        let mut holding = budget.holding();
        let id = holding.next;
        holding.next += 1;
        let holder = Holder {
            page,
            plugin: None,
            len: 0,
        };
        holding.pages.insert(id, holder);
        Self {
            budget: Arc::clone(budget),
            page: id,
        }
    }

    /// What the page takes from now on counts for this plugin.
    pub fn is_of(&self, plugin: &PluginId) {
        if let Some(holder) = self.budget.holding().pages.get_mut(&self.page) {
            holder.plugin = Some(Arc::new(plugin.clone()));
        }
    }

    /// Takes so much for the page, which may end other pages and this one, too.
    /// None when nobody has anything to give up. To be called without anything
    /// of a page locked.
    pub fn take(&self, len: usize) -> Option<Held> {
        loop {
            let fullest = {
                let mut holding = self.budget.holding();
                if holding.total + len <= self.budget.most {
                    return Some(Held {
                        budget: Arc::clone(&self.budget),
                        page: Some(self.page),
                        plugin: holding.take(self.page, len),
                        len,
                    });
                }
                holding.fullest()
            };
            match fullest {
                Fullest::Page(page) => page.make_room(),
                Fullest::Going => std::thread::yield_now(),
                Fullest::Nobody => return None,
            }
        }
    }
}

impl Drop for Share {
    fn drop(&mut self) {
        self.budget.holding().pages.remove(&self.page);
    }
}

impl Held {
    pub fn len(&self) -> usize {
        self.len
    }

    /// Takes over what another one of the same page holds.
    pub fn absorb(&mut self, mut other: Self) {
        self.len += core::mem::take(&mut other.len);
    }

    /// No longer needs this much of it.
    pub fn give_back(&mut self, len: usize) {
        let len = len.min(self.len);
        self.len -= len;
        let mut holding = self.budget.holding();
        holding.give_back(&self.plugin, len);
        holding.leave(self.page, len);
    }

    /// Parts with this much of it, which the page can no longer give up.
    pub fn part_with(&mut self, len: usize) -> Self {
        let len = len.min(self.len);
        self.len -= len;
        self.budget.holding().leave(self.page, len);
        Self {
            budget: Arc::clone(&self.budget),
            page: None,
            plugin: self.plugin.clone(),
            len,
        }
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        self.give_back(self.len);
    }
}

#[cfg(test)]
mod tests;
