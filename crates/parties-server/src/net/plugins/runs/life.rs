//! One plugin, from the first time it is wanted until it is removed.

use std::sync::Arc;
use std::time::Duration;

use parties_perm::Timestamp;
use parties_plugin_api::manifest::PluginId;
use parties_plugin_host::{End, Failure, Restarts};
use tokio::sync::watch;
use tokio::time::Instant;

use super::mark::Mark;
use super::{Fault, Machine, Order, Running};
use crate::net::wall_clock;
use crate::plugins::{FailedBecause, RunId, RunState, WantedRun};

/// Does what it is told, one thing after the other: a run has ended before the
/// next begins and before the files go. Over when nobody tells it anything any
/// more. When the files of the plugin did not go it is over too, and the next
/// one tries again: until they have, the plugin cannot be wanted.
pub(super) async fn live(
    machine: Arc<impl Machine>,
    plugin: PluginId,
    mut orders: watch::Receiver<Order>,
    mark: Arc<Mark>,
) {
    loop {
        let order = orders.borrow_and_update().clone();
        match order {
            Order::Rest => {}
            Order::Run(wanted) => {
                let id = wanted.id;
                let counted = mark.one_more();
                let life = Life {
                    machine: &*machine,
                    plugin: &plugin,
                    mark: &mark,
                    orders: &mut orders,
                };
                life.run(wanted).await;
                drop(counted);
                if is_wanted(&orders.borrow(), id) {
                    // It ended because nobody tells it anything any more.
                    return;
                }
                continue;
            }
            Order::Remove(removal) => {
                let is_settled = machine.remove(&plugin, removal.keep_files).await
                    && machine.removed(&plugin).await;
                if !is_settled {
                    return;
                }
            }
        }
        if orders.changed().await.is_err() {
            return;
        }
    }
}

struct Life<'a, M> {
    machine: &'a M,
    plugin: &'a PluginId,
    mark: &'a Mark,
    orders: &'a mut watch::Receiver<Order>,
}

impl<M: Machine> Life<'_, M> {
    /// Keeps the plugin running for as long as this run is wanted.
    async fn run(mut self, wanted: WantedRun) {
        let mut code = None;
        let mut restarts = Restarts::default();
        loop {
            self.report(wanted.id, RunState::Preparing).await;
            let fault = match self.once(&wanted, &mut code).await {
                Some(fault) => fault,
                None => return,
            };
            let delay = fault
                .again
                .then(|| restarts.failed(Instant::now().into_std()));
            tracing::warn!(
                plugin = %self.plugin,
                reason = fault.reason,
                again_in_s = delay.map(|delay| delay.as_secs()),
                "a plugin does not run"
            );
            let state = RunState::Failed {
                because: fault.because,
                reason: fault.reason,
                retry_at: delay.map(later),
            };
            self.report(wanted.id, state).await;
            tokio::select! {
                () = superseded(self.orders, wanted.id) => return,
                () = sleep(delay) => {}
            }
        }
    }

    /// Compiles the plugin if need be and runs it once. Why it ended, or `None`
    /// when that was wanted.
    async fn once(&mut self, wanted: &WantedRun, code: &mut Option<M::Code>) -> Option<Fault> {
        let unwanted = superseded(self.orders, wanted.id);
        if let Err(fault) = self.mark.set(self.machine, unwanted).await? {
            return Some(fault);
        }
        let code = match code {
            Some(code) => code,
            None => tokio::select! {
                biased;
                () = superseded(self.orders, wanted.id) => return None,
                prepared = self.machine.prepare(self.plugin, wanted) => match prepared {
                    Ok(prepared) => code.insert(prepared),
                    Err(fault) => return Some(fault),
                },
            },
        };
        // The settings it begins with are those of now or later: one change
        // told too often does no harm.
        self.orders.mark_unchanged();
        let mut run = match self.machine.start(self.plugin, wanted, code) {
            Ok(run) => run,
            Err(fault) => return Some(fault),
        };
        if !is_wanted(&self.orders.borrow(), wanted.id) {
            stop(run).await;
            return None;
        }
        self.report(wanted.id, run.state()).await;
        run.let_ask();
        loop {
            tokio::select! {
                end = run.ended() => return Some(fault_of(&end)),
                changed = self.orders.changed() => {
                    if changed.is_err() || !is_wanted(&self.orders.borrow(), wanted.id) {
                        stop(run).await;
                        return None;
                    }
                    run.configured();
                }
            }
        }
    }

    async fn report(&self, run: RunId, state: RunState) {
        self.machine.report(self.plugin, run, state).await;
    }
}

async fn stop(mut run: impl Running) {
    // One the world was never told of may be waiting to ask it.
    run.let_ask();
    run.stop();
    run.ended().await;
}

async fn sleep(delay: Option<Duration>) {
    match delay {
        Some(delay) => tokio::time::sleep(delay).await,
        None => std::future::pending().await,
    }
}

fn later(delay: Duration) -> Timestamp {
    let delay = u64::try_from(delay.as_millis()).unwrap_or(u64::MAX);
    Timestamp(wall_clock().0.saturating_add(delay))
}

fn is_wanted(order: &Order, run: RunId) -> bool {
    matches!(order, Order::Run(wanted) if wanted.id == run)
}

/// Waits until this run is no longer wanted.
async fn superseded(orders: &mut watch::Receiver<Order>, run: RunId) {
    // An error is that nobody tells this plugin anything any more.
    let _ = orders.wait_for(|order| !is_wanted(order, run)).await;
}

/// Why a run ended that was wanted. What the plugin itself said stands in its
/// log, which only the owner reads.
fn fault_of(end: &End) -> Fault {
    let reason = match end {
        End::Finished => "the plugin ended by itself",
        End::CutOff => "the plugin did not end when it was told to",
        End::Failed(Failure::Error(_)) => "the plugin gave up, and its log says why",
        End::Failed(Failure::Trap(_)) => "the plugin broke off, and its log says why",
        End::Failed(Failure::Memory(_)) => "the plugin asked for more memory than it may have",
        End::Failed(Failure::Hanging) => "the plugin does not answer",
        End::Failed(Failure::Folder(_)) => "the folder of the plugin cannot be used",
        End::Failed(Failure::Host) => "a fault of the server itself ended the plugin",
    };
    let because = match end {
        End::Failed(Failure::Folder(_) | Failure::Host) => FailedBecause::Server,
        End::Failed(Failure::Memory(_)) => FailedBecause::Memory,
        End::CutOff | End::Failed(Failure::Hanging) => FailedBecause::NoAnswer,
        End::Finished | End::Failed(Failure::Error(_) | Failure::Trap(_)) => FailedBecause::Plugin,
    };
    Fault {
        reason: reason.to_owned(),
        because,
        again: true,
    }
}
