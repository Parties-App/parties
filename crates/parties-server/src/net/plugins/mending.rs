//! The parts of packages that could not be written at the start: the disk was
//! full, or another program had a file. The plugin runs without them, and no
//! member gets its face, its pictures or its pages. So they are tried again
//! until they are there or the package is not installed any more, first as
//! patiently as every file and then at a pace that slows down.

use std::time::Duration;

use parties_plugin_api::manifest::PluginId;
use parties_proto::limits::CONTENT_HASH_LEN;
use tokio::sync::{mpsc, oneshot};

use super::store::PluginStore;
use super::{Command, HostAction, on_disk, on_disk_patiently};
use crate::World;
use crate::outcome::Outcome;

/// The longest wait before the parts are tried again.
const MENDED_WITHIN: Duration = Duration::from_secs(60 * 60);

/// The wait after each round that left something to do: twice as long each time.
fn waits(first: Duration) -> impl Iterator<Item = Duration> {
    core::iter::successors(Some(first), |wait| Some(wait.saturating_mul(2)))
        .map(|wait| wait.min(MENDED_WITHIN))
}

/// An installed package whose parts are not on the disk.
#[derive(Clone, Debug)]
pub(super) struct Lacking {
    pub plugin: PluginId,
    pub sha512: [u8; CONTENT_HASH_LEN],
}

/// Asks the world, or tells it something. `None`: it has ended.
async fn with_world<T: Send + 'static>(
    world: &mpsc::Sender<Command>,
    ask: impl FnOnce(&mut World) -> T + Send + 'static,
) -> Option<T> {
    let (reply, answer) = oneshot::channel();
    let act: HostAction = Box::new(move |world, _| {
        let _ = reply.send(ask(world));
        Outcome::default()
    });
    world.send(Command::Host { act }).await.ok()?;
    answer.await.ok()
}

/// Whether the parts are to be tried again. Its log is told once that they are
/// not there, and once that they are.
async fn is_lacking(
    world: &mpsc::Sender<Command>,
    store: &PluginStore,
    lacking: &Lacking,
    is_told: bool,
) -> Option<bool> {
    let Lacking { plugin, sha512 } = lacking.clone();
    let is_installed = with_world(world, move |world| world.has_package(&plugin, &sha512));
    if !is_installed.await? {
        return Some(false);
    }
    let Lacking { plugin, sha512 } = lacking.clone();
    let store = store.clone();
    let work = move || store.mend(&plugin, &sha512);
    let mended = if is_told {
        on_disk(work).await?
    } else {
        on_disk_patiently(work).await?
    };
    let are_there = mended.is_ok();
    if let Err(error) = mended {
        tracing::warn!(plugin = %lacking.plugin, %error, "the parts of a plugin still cannot be written");
    }
    if are_there || !is_told {
        let Lacking { plugin, sha512 } = lacking.clone();
        let tell = move |world: &mut World| {
            if world.has_package(&plugin, &sha512) {
                world.parts_are_there(&plugin, are_there);
            }
        };
        with_world(world, tell).await?;
    }
    Some(!are_there)
}

/// Writes the parts of these packages, for as long as it takes.
pub(super) async fn mend(
    world: mpsc::Sender<Command>,
    store: PluginStore,
    mut lacking: Vec<Lacking>,
    first_wait: Duration,
) {
    let mut is_told = false;
    let mut waits = waits(first_wait);
    while !lacking.is_empty() {
        let mut still = Vec::new();
        for one in lacking {
            match is_lacking(&world, &store, &one, is_told).await {
                Some(true) => still.push(one),
                Some(false) => {}
                None => return,
            }
        }
        lacking = still;
        is_told = true;
        if !lacking.is_empty()
            && let Some(wait) = waits.next()
        {
            tokio::time::sleep(wait).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use parties_identity::SigningKey;

    use super::*;
    use crate::Storage;
    use crate::net::wall_clock;
    use crate::settings::WorldConfig;

    #[test]
    fn each_wait_is_twice_as_long_up_to_an_hour() {
        let waits: Vec<_> = waits(Duration::from_secs(60)).take(8).collect();
        let minutes = [1, 2, 4, 8, 16, 32, 60, 60];
        assert_eq!(waits, minutes.map(|wait| Duration::from_secs(wait * 60)));
    }

    /// A plugin that was removed is not tried for ever.
    #[tokio::test(start_paused = true)]
    async fn nothing_is_mended_that_is_not_installed() {
        let root = std::env::temp_dir().join(format!("parties-mending-{}", std::process::id()));
        let store = PluginStore::open(&root, &BTreeMap::new(), &BTreeMap::new()).0;
        let config = WorldConfig::new(SigningKey::from_seed(&[9; 32]).public_key());
        let storage = Storage::open_in_memory().expect("a database");
        let mut world = World::open(storage, config, wall_clock()).expect("a world");
        let (commands, mut asked) = mpsc::channel(1);
        let one = Lacking {
            plugin: PluginId::parse("org.example.music").expect("an id"),
            sha512: [1; CONTENT_HASH_LEN],
        };
        let mending = mend(commands, store, vec![one], Duration::from_secs(60));
        let mending = tokio::spawn(mending);
        let mut times = 0;
        while let Some(command) = asked.recv().await {
            let Command::Host { act } = command else {
                panic!("it only asks");
            };
            act(&mut world, wall_clock());
            times += 1;
            assert_eq!(times, 1, "once is enough");
        }
        mending.await.expect("it ended");
        let _ = std::fs::remove_dir_all(&root);
    }
}
