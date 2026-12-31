//! Plugins whose code calls the host again and again and does nothing else.

use std::sync::Arc;
use std::time::{Duration, Instant};

use parties_plugin_api::Manifest;
use parties_plugin_host::{End, Patience, Run, Start};
use tempfile::TempDir;

use crate::common::{Escape, FOREVER, Files, MANIFEST, Party, host};
use crate::made::{CALLS, When, component};

/// The channel it posts to before the calls, and the one behind them.
const BEGUN: u64 = 1;
const THROUGH: u64 = 2;

/// It has no patience with one that is to stop.
const AT_ONCE: Patience = Patience {
    hanging: FOREVER,
    stopping: Duration::ZERO,
};

/// A plugin that asks for the time in a party that takes long to say it. It
/// does so 8,000 times in a row, which is 16 seconds at least.
struct Asking {
    run: Run,
    party: Arc<Party>,
    _files: Files,
}

impl Asking {
    async fn start(when: When) -> Self {
        const TIMES: usize = 8000;
        let [time, ..] = &CALLS;
        let code = component(time, TIMES, when);
        let code = host().compile(code).await.expect("it is one");
        let manifest = format!("{MANIFEST}[capabilities]\nchat-post = true\n");
        let manifest = Manifest::parse(&manifest).expect("a manifest");
        let files = Files(TempDir::new().expect("a folder"));
        let (party, _) = Party::new();
        *party.now_takes.lock().expect("a time") = Duration::from_millis(2);
        let mut start = Start::new(code, manifest, files.0.path().join("files"), party.clone());
        start.patience = AT_ONCE;
        let run = host().start(start).expect("the plugin starts");
        let asking = Self {
            run,
            party,
            _files: files,
        };
        until(|| asking.has_posted(BEGUN)).await;
        // Its time counts whenever it gives the thread back, and not before.
        let taken = || asking.run.meter().read().processor;
        let before = taken();
        until(|| taken() > before).await;
        assert!(!asking.has_posted(THROUGH), "{when:?}: it was one slice");
        asking
    }

    fn has_posted(&self, channel: u64) -> bool {
        let posts = self.party.posts.lock().expect("the messages");
        posts.iter().any(|(to, _)| *to == channel)
    }
}

async fn until(is_so: impl Fn() -> bool) {
    let start = Instant::now();
    while !is_so() {
        assert!(start.elapsed() < FOREVER, "it never came");
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
}

#[tokio::test]
async fn a_plugin_that_only_calls_the_host_is_stopped_in_the_middle() {
    let mut other = Escape::start().await;
    for when in [When::Starting, When::Running, When::Hearing] {
        let mut asking = Asking::start(when).await;
        other.expect(&[("say hello", "say hello")]).await;
        asking.run.stop();
        assert_eq!(asking.run.ended().await, End::CutOff, "{when:?}");
        assert!(!asking.has_posted(THROUGH), "{when:?}");
    }
}

/// As when the server ends.
#[tokio::test]
async fn a_plugin_that_only_calls_the_host_is_gone_when_nobody_holds_it() {
    for when in [When::Starting, When::Running, When::Hearing] {
        let asking = Asking::start(when).await;
        let Asking { run, party, .. } = asking;
        drop(run);
        until(|| Arc::strong_count(&party) == 1).await;
        let posts = party.posts.lock().expect("the messages").len();
        assert_eq!(posts, 1, "{when:?}");
    }
}
