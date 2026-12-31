//! How a page gets what it runs on: which parts its plugin has now, fetched and
//! made ready.

use std::collections::BTreeMap;
use std::sync::Arc;

use tokio::time::{Instant, timeout, timeout_at};

use super::driver::{Driver, Used};
use super::standing::{Standing, Wanted, standing};
use crate::limits::{PAGE_ACTIVITY_WITHIN, PAGE_PROGRESS_EVERY};
use crate::parts::{PartError, PartRequest, PluginAssets, PluginCode};
use crate::plugin_page::board::Plain;
use crate::plugin_page::{PluginPageEnd, PluginPageState};
use crate::state::SessionState;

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
        let shared = Arc::clone(&self.shared);
        let codes = &shared.plugin_pages.codes;
        if core::mem::take(&mut self.all_the_same) {
            self.trusted = Some(parts.code);
        }
        let is_trusted = self.trusted == Some(parts.code);
        if !is_trusted && codes.is_suspect(parts.code).await {
            return Err(PluginPageEnd::EndedWhileOpen);
        }
        let (code, assets) = match self.fetch(parts).await {
            Ok(fetched) => fetched,
            Err(PartError::Replaced | PartError::NoSuchPlugin) => return Ok(false),
            Err(PartError::Ended) => return Err(self.left()),
            Err(error) => return Err(error.into()),
        };
        self.stands(PluginPageState::Preparing);
        let component = code.component.clone();
        // It has a place among the parts in use until the compiler is done.
        drop(code);
        let code = codes.load(parts.code, component).await?;
        if is_trusted {
            codes.trust(parts.code).await;
        }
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

    async fn fetch(
        &mut self,
        parts: &Wanted,
    ) -> Result<(Arc<PluginCode>, Arc<PluginAssets>), PartError> {
        let mut code = self.session.plugin_code(&parts.plugin).await?;
        let mut assets = match parts.assets {
            Some(_) => Some(self.assets(&parts.plugin).await?),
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

    /// Those of an update go beside those that are drawn, unless there is no
    /// place for both.
    async fn assets(&mut self, plugin: &str) -> Result<PartRequest<PluginAssets>, PartError> {
        let asked = self.session.plugin_assets(plugin).await;
        let (Err(PartError::TooMany), Some(used)) = (&asked, &mut self.used) else {
            return asked;
        };
        used.assets = no_assets();
        self.board.say(Plain::forget_assets);
        self.session.plugin_assets(plugin).await
    }
}

fn no_assets() -> Arc<PluginAssets> {
    Arc::new(PluginAssets {
        files: BTreeMap::new(),
    })
}
