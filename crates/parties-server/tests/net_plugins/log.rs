//! What the server writes into its log about plugins.

use core::fmt::{Debug, Write as _};
use core::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use parties_proto::v2::plugin_setting_change::Value;
use parties_proto::v2::{self, PluginSecret, PluginState, StatusCode, client_frame::Body};
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Metadata, Subscriber};

use super::runs::{turned_on, until, until_logged};
use super::wire::{TempDir, claim, soon, start, test_limits};
use super::{MUSIC, OWNER, install, music, place, remove, restarted, setting};

const SECRET: &str = "what-nobody-but-the-plugin-reads";

/// All that is logged in this process, as text.
struct Log {
    text: Mutex<String>,
    spans: AtomicU64,
}

struct Fields<'a>(&'a mut String);

impl Visit for Fields<'_> {
    fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
        let _ = write!(self.0, " {}={value:?}", field.name());
    }
}

impl Log {
    fn write(&self, record: impl FnOnce(&mut Fields<'_>)) {
        let mut text = self.text.lock().expect("the log");
        record(&mut Fields(&mut text));
        text.push('\n');
    }
}

impl Subscriber for &'static Log {
    fn enabled(&self, _: &Metadata<'_>) -> bool {
        true
    }

    fn new_span(&self, span: &Attributes<'_>) -> Id {
        self.write(|fields| span.record(fields));
        Id::from_u64(self.spans.fetch_add(1, Ordering::Relaxed) + 1)
    }

    fn record(&self, _: &Id, values: &Record<'_>) {
        self.write(|fields| values.record(fields));
    }

    fn record_follows_from(&self, _: &Id, _: &Id) {}

    fn event(&self, event: &Event<'_>) {
        self.write(|fields| event.record(fields));
    }

    fn enter(&self, _: &Id) {}

    fn exit(&self, _: &Id) {}
}

fn log() -> &'static Log {
    static LOG: OnceLock<Log> = OnceLock::new();
    let log = LOG.get_or_init(|| Log {
        text: Mutex::new(String::new()),
        spans: AtomicU64::new(0),
    });
    tracing::subscriber::set_global_default(log).expect("the only one of this program");
    log
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_secret_reaches_the_plugin_and_nothing_else() {
    let log = log();
    let dir = TempDir::new("plugin-log");
    let server = start(dir.path(), test_limits());
    let mut owner = claim(&server, OWNER).await;
    let package = music("1.0.0").pack();
    install(&mut owner, &package).await.expect("installed");
    let secret = |value: String| Value::Secret(PluginSecret { value });
    owner.ok(setting("token", secret(SECRET.to_owned()))).await;
    // Refused, and what is refused may be logged too.
    for (key, value) in [
        ("token", format!("{SECRET}\n")),
        ("greeting", SECRET.to_owned()),
    ] {
        let answer = owner.request(setting(key, secret(value))).await;
        assert_eq!(
            answer.status.expect("a refusal").code(),
            StatusCode::Invalid
        );
    }
    let (server, _owner) = restarted(server, &dir).await;
    std::fs::write(place(&dir).join("package.pplug"), "damaged").expect("written");
    let (server, mut owner) = restarted(server, &dir).await;
    owner.ok(remove(false)).await;
    let (server, mut owner) = restarted(server, &dir).await;

    // It reaches the plugin, which says it aloud and breaks off with it.
    let orders = "party setting token;give-up-after setting token";
    turned_on(&mut owner, MUSIC, SECRET, orders).await;
    let info = until(&mut owner, MUSIC, PluginState::Failed).await;
    assert!(!info.reason.contains(SECRET), "{}", info.reason);
    until_logged(&mut owner, MUSIC, SECRET).await;
    let audit = Body::FetchAuditLog(v2::FetchAuditLog::default());
    let audit = format!("{:?}", owner.bulk(audit).await);
    assert!(audit.contains("setting.token") && !audit.contains(SECRET));

    let text = log.text.lock().expect("the log").clone();
    assert!(!text.contains(SECRET));
    // It does say which plugin lacks its package.
    assert!(text.contains(MUSIC) && text.contains("missing or damaged"));
    // And why one does not run, in words of ours.
    assert!(text.contains("the plugin gave up"));
    soon(server.server.shutdown()).await.expect("stopped");
}
