//! The one place that owns the runs of the plugins.
//!
//! [`keep`] hears from the world which plugins are wanted and gives every
//! plugin a task of its own ([`life`]), which starts it, starts it again after
//! a fault, ends it, and removes its files. The world waits for none of them:
//! it leaves what it wants in a `watch` channel, where only the last counts,
//! and is told what became of it with a command.
//!
//! What there is to run is behind [`Machine`], so that the order and the times
//! are tried without a plugin.

mod life;
mod mark;

use std::collections::BTreeMap;
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use parties_plugin_api::manifest::PluginId;
use parties_plugin_host::End;
use tokio::sync::{oneshot, watch};
use tokio::task::JoinSet;

use self::mark::Mark;
use crate::plugins::{FailedBecause, PluginRuns, Removal, RunId, RunState, WantedRun};

/// When it is tried again to write down that no plugin runs any more, or that
/// what the start found is settled.
const NOTED_AGAIN: Duration = Duration::from_secs(60);

/// Why a plugin does not run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Fault {
    /// In words for those who administer the server: neither a path nor
    /// anything the plugin said is in them.
    pub reason: String,
    /// Whose fault it is.
    pub because: FailedBecause,
    /// It may go better another time.
    pub again: bool,
}

impl Fault {
    /// Nothing that can end the server begins before that is written down.
    pub fn not_noted() -> Self {
        Self {
            reason: "the server cannot write to the folder of the plugins".to_owned(),
            because: FailedBecause::Server,
            again: true,
        }
    }
}

/// What runs plugins.
pub(super) trait Machine: Send + Sync + 'static {
    /// A plugin that is ready to run.
    type Code: Send + Sync;
    /// One that runs. Dropping it ends it.
    type Run: Running;

    /// Compiles a plugin, after those that came before.
    fn prepare(
        &self,
        plugin: &PluginId,
        wanted: &WantedRun,
    ) -> impl Future<Output = Result<Self::Code, Fault>> + Send;

    /// Starts it.
    fn start(
        &self,
        plugin: &PluginId,
        wanted: &WantedRun,
        code: &Self::Code,
    ) -> Result<Self::Run, Fault>;

    /// Tells the world what became of a run.
    fn report(
        &self,
        plugin: &PluginId,
        run: RunId,
        state: RunState,
    ) -> impl Future<Output = ()> + Send;

    /// Removes the files of a plugin. Whether they are gone.
    fn remove(&self, plugin: &PluginId, keep_files: bool) -> impl Future<Output = bool> + Send;

    /// Tells the world that they are. Whether it wrote that down.
    fn removed(&self, plugin: &PluginId) -> impl Future<Output = bool> + Send;

    /// Writes down that plugins run, or that none does any more. An error is
    /// why that is not on the disk.
    fn note_running(&self, running: bool) -> impl Future<Output = Result<(), Fault>> + Send;

    /// Writes down that what the start found is settled. Whether that is on the
    /// disk.
    fn note_settled(&self) -> impl Future<Output = bool> + Send;

    /// Writes down that the server was told to end, and whether what the start
    /// found is settled.
    fn note_stopping(&self, settled: bool) -> impl Future<Output = ()> + Send;
}

/// A plugin that runs.
pub(super) trait Running: Send + 'static {
    /// Waits until it has ended and let go of everything.
    fn ended(&mut self) -> impl Future<Output = End> + Send;
    /// Asks it to end, for which it has a few seconds.
    fn stop(&self);
    /// Tells it that its settings are others, or its channels.
    fn configured(&self);
    /// What the world is told while it runs.
    fn state(&self) -> RunState;
    /// Lets it ask the world. Until the world was told of it the plugin would
    /// never hear of what changes after an answer.
    fn let_ask(&self);
}

/// What the task of a plugin is to do.
#[derive(Clone, Debug)]
enum Order {
    /// Nothing: the plugin is off.
    Rest,
    /// The plugin runs.
    Run(WantedRun),
    /// The plugin ends, and then its files go.
    Remove(Removal),
}

impl Order {
    fn is(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Rest, Self::Rest) => true,
            (Self::Run(one), Self::Run(other)) => {
                (one.id, one.configuration) == (other.id, other.configuration)
            }
            (Self::Remove(one), Self::Remove(other)) => one == other,
            _ => false,
        }
    }
}

/// The tasks of the plugins.
#[derive(Default)]
struct Lives {
    /// How each is told what to do. A plugin that is off keeps its task, which
    /// may still wait for it to end; one that was removed keeps it until the
    /// world no longer names it, so that nothing is removed twice.
    orders: BTreeMap<PluginId, watch::Sender<Order>>,
    mark: Arc<Mark>,
    tasks: JoinSet<()>,
}

impl Lives {
    /// Whether the world knows that the files of a plugin are gone, or its task
    /// is: either way there is nothing left to tell it.
    fn is_over(orders: &watch::Sender<Order>) -> bool {
        orders.is_closed() || matches!(*orders.borrow(), Order::Remove(_))
    }

    /// Ends what runs of the plugins that nobody names, and forgets those that
    /// were removed.
    fn rest_but_for(&mut self, runs: &PluginRuns) {
        self.orders.retain(|plugin, orders| {
            if runs.wanted.contains_key(plugin) || runs.gone.contains_key(plugin) {
                return true;
            }
            if Self::is_over(orders) {
                return false;
            }
            orders.send_if_modified(|now| {
                let was_on = !matches!(now, Order::Rest);
                *now = Order::Rest;
                was_on
            });
            true
        });
    }

    fn order(&mut self, machine: &Arc<impl Machine>, plugin: &PluginId, order: Order) {
        let orders = self.orders.get(plugin).filter(|orders| !orders.is_closed());
        if let Some(orders) = orders {
            orders.send_if_modified(|now| {
                let is_new = !now.is(&order);
                if is_new {
                    *now = order;
                }
                is_new
            });
            return;
        }
        let (orders, heard) = watch::channel(order);
        self.orders.insert(plugin.clone(), orders);
        let (machine, mark) = (Arc::clone(machine), Arc::clone(&self.mark));
        self.tasks
            .spawn(life::live(machine, plugin.clone(), heard, mark));
    }
}

/// Keeps the plugins as the world wants them until `stop` is told or dropped.
/// Then all of them end at the same time.
pub(super) async fn keep(
    machine: Arc<impl Machine>,
    mut wanted: watch::Receiver<PluginRuns>,
    mut stop: oneshot::Receiver<()>,
) {
    let mut lives = Lives::default();
    let mut running = lives.mark.running();
    let mut settled = false;
    loop {
        let runs = wanted.borrow_and_update().clone();
        running.mark_unchanged();
        // Before a run writes its own: what was found is not to turn off again
        // what somebody turned on.
        if runs.settled && !settled {
            // Where nothing can be written each note takes a second, and the end
            // of the server writes what this one and the next would.
            settled = tokio::select! {
                biased;
                _ = &mut stop => break,
                is_settled = machine.note_settled() => is_settled,
            };
        }
        for (plugin, run) in &runs.wanted {
            lives.order(&machine, plugin, Order::Run(run.clone()));
        }
        for (plugin, removal) in &runs.gone {
            lives.order(&machine, plugin, Order::Remove(*removal));
        }
        lives.rest_but_for(&runs);
        while lives.tasks.try_join_next().is_some() {}
        let noted = async { !runs.wanted.is_empty() || lives.mark.clear(&*machine).await };
        let is_noted = tokio::select! {
            biased;
            _ = &mut stop => break,
            is_noted = noted => is_noted,
        };
        tokio::select! {
            changed = wanted.changed() => if changed.is_err() {
                break;
            },
            // The sender is in `lives`.
            _ = running.changed() => {}
            () = tokio::time::sleep(NOTED_AGAIN), if !is_noted || settled != runs.settled => {}
            _ = &mut stop => break,
        }
    }
    let settled = wanted.borrow().settled;
    machine.note_stopping(settled).await;
    lives.orders.clear();
    while lives.tasks.join_next().await.is_some() {}
    // The world answered while they ended.
    if wanted.borrow().settled != settled {
        machine.note_stopping(true).await;
    }
}

#[cfg(test)]
mod tests;
