//! How a page gets what it runs on: which parts its plugin has now, fetched and
//! made ready.

use std::collections::BTreeMap;
use std::sync::Arc;

use tokio::time::{Instant, sleep, timeout, timeout_at};

use super::driver::{Driver, Used};
use super::standing::{Standing, Wanted, standing};
use crate::limits::{PAGE_ACTIVITY_WITHIN, PAGE_PLACE_WITHIN, PAGE_PROGRESS_EVERY, PAGE_RETRY_MIN};
use crate::parts::{PartError, PartRequest, PluginAssets, PluginCode};
use crate::plugin_page::board::Plain;
use crate::plugin_page::{CodeFault, PageCodeName, PluginPageEnd, PluginPageState, UnexpectedEnd};
use crate::session::parts::Asker;
use crate::state::SessionState;

/// The parts of a page, whole.
type Fetched = (Arc<PluginCode>, Arc<PluginAssets>);

impl Driver {
    /// Waits until the plugin of the activity runs. Its parts.
    pub(super) async fn wanted(&mut self) -> Result<Wanted, PluginPageEnd> {
        self.stands(PluginPageState::Connecting);
        let heard_by = Instant::now() + PAGE_ACTIVITY_WITHIN;
        loop {
            let state = self.reader.snapshot();
            let until = match standing(&state, self.activity_id) {
                Standing::Runs(parts) => {
                    self.plugin = Some(parts.plugin.clone());
                    self.check(&parts)?;
                    return Ok(parts);
                }
                Standing::Over(end) => return Err(end),
                Standing::Waits => None,
                Standing::Missing if self.plugin.is_none() => Some(heard_by),
                Standing::Missing => return Err(self.settled(PluginPageEnd::ActivityEnded).await),
            };
            let changed = self.reader.changed();
            let changed = match until {
                Some(until) => timeout_at(until, changed).await,
                None => Ok(changed.await),
            };
            if changed.map_err(|_| PluginPageEnd::NotFound)?.is_none() {
                return Err(self.left());
            }
        }
    }

    /// Whether the plugin is still the one the page was wanted of, for whoever
    /// wants no other ([`RunPage::only`](crate::plugin_page::RunPage::only)).
    fn check(&mut self, parts: &Wanted) -> Result<(), PluginPageEnd> {
        let Some(only) = self.only else {
            return Ok(());
        };
        let first = self.first.get_or_insert_with(|| parts.clone());
        if only.0 == parts.code && first == parts {
            Ok(())
        } else {
            Err(PluginPageEnd::Updated)
        }
    }

    /// Has the code of these parts ready. `false` when the plugin has others
    /// meanwhile, or none.
    pub(super) async fn prepare(&mut self, parts: &Wanted) -> Result<bool, PluginPageEnd> {
        if self.used.as_ref().is_some_and(|used| used.parts == *parts) {
            return Ok(true);
        }
        let mut reader = self.session.reader();
        let activity_id = self.activity_id;
        let is_other = |state: &SessionState| match standing(state, activity_id) {
            Standing::Runs(now) => now != *parts,
            Standing::Waits => false,
            Standing::Missing | Standing::Over(_) => true,
        };
        tokio::select! {
            _ = reader.wait_for(is_other) => Ok(false),
            ready = self.make_ready(parts) => ready,
        }
    }

    async fn make_ready(&mut self, parts: &Wanted) -> Result<bool, PluginPageEnd> {
        let codes = Arc::clone(&self.place.pages.codes);
        if let Some(during) = codes.ended_with(parts.code).await {
            let code = PageCodeName(parts.code);
            return Err(PluginPageEnd::PartiesEnded(UnexpectedEnd::new(
                during, code,
            )));
        }
        let (code, assets) = match self.fetch(parts).await {
            Ok(fetched) => fetched,
            // An update may have gone by between the state and the request.
            Err(PartError::Replaced | PartError::NoSuchPlugin | PartError::NoSuchPart) => {
                return Ok(false);
            }
            Err(PartError::Ended) => return Err(self.left()),
            Err(error) => return Err(error.into()),
        };
        self.stands(PluginPageState::Preparing);
        let component = code.component.clone();
        // It has a place among the parts in use until the compiler is done.
        drop(code);
        let board = Arc::clone(&self.board);
        let waits = move |waits| {
            let state = if waits {
                PluginPageState::Waiting
            } else {
                PluginPageState::Preparing
            };
            board.say(|plain| plain.stands(state));
        };
        let code = match codes.load(parts.code, component, waits).await {
            // What it ran on before may have the room, here and in the other
            // pages of the plugin, which do the same.
            Err(PluginPageEnd::Code(CodeFault::NoRoom)) if self.used.is_some() => {
                self.let_go().await;
                return Ok(false);
            }
            loaded => loaded?,
        };
        let parts = parts.clone();
        let old = self.used.replace(Used {
            parts,
            code,
            assets,
        });
        if let Some(old) = old {
            old.code.release().await;
        }
        Ok(true)
    }

    /// The parts of an update have the place of those they replace. When there
    /// are more versions in use than that is for, the pages of the plugin let go
    /// of what they had, the pictures of what is drawn included, and wait a
    /// moment for each other.
    async fn fetch(&mut self, parts: &Wanted) -> Result<Fetched, PartError> {
        let until = Instant::now() + PAGE_PLACE_WITHIN;
        let is_update = self.has_run || self.used.is_some();
        loop {
            match self.fetch_now(parts).await {
                Err(PartError::TooMany) if is_update && Instant::now() < until => {
                    self.let_go().await;
                    self.board.say(Plain::forget_assets);
                    sleep(PAGE_RETRY_MIN).await;
                }
                fetched => return fetched,
            }
        }
    }

    async fn fetch_now(&mut self, parts: &Wanted) -> Result<Fetched, PartError> {
        // Who opened the page pressed something once.
        let by = core::mem::replace(&mut self.asks, Asker::Client);
        let mut code = self.session.plugin_code_for(&parts.plugin, by).await?;
        let mut assets = match parts.assets {
            Some(_) => Some(self.session.plugin_assets_for(&parts.plugin, by).await?),
            None => None,
        };
        loop {
            let of_assets = |of: fn(&PartRequest<_>) -> u64| assets.as_ref().map_or(0, of);
            self.stands(PluginPageState::Fetching {
                received: code.received() + of_assets(PartRequest::received),
                size: code.size() + of_assets(PartRequest::size),
            });
            let both = async {
                let assets = async {
                    match &mut assets {
                        Some(assets) => assets.ready().await,
                        None => Ok(no_assets()),
                    }
                };
                tokio::try_join!(code.ready(), assets)
            };
            if let Ok(both) = timeout(PAGE_PROGRESS_EVERY, both).await {
                let both = both?;
                // The plugin may have become another before it was asked for.
                let is_it = both.0.sha512 == parts.code;
                return if is_it {
                    Ok(both)
                } else {
                    Err(PartError::Replaced)
                };
            }
        }
    }
}

fn no_assets() -> Arc<PluginAssets> {
    Arc::new(PluginAssets {
        files: BTreeMap::new(),
    })
}

#[cfg(test)]
mod tests;
