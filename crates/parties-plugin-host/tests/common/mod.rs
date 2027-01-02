//! `plugins/escape`, built and running, and a party that only a test has.

pub mod alone;
pub mod endings;
pub mod grown;
mod guest;
pub mod outside;
mod party;
mod patient;

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use parties_plugin_api::Manifest;
use parties_plugin_host::world::{Activity, ActivityStatus, Command, Member, View};
use parties_plugin_host::{Code, End, HostOptions, Log, PluginHost, Run, Start};
use tempfile::TempDir;
use tokio::sync::{OnceCell, mpsc};

pub use guest::escape;
pub use party::{BREAKS, Done, Party, Sound};

/// Nothing in these tests takes this long unless it hangs.
pub const FOREVER: Duration = Duration::from_secs(30);
/// The channel every activity is in.
pub const CHANNEL: u64 = 7;
/// The member whose page says what to do.
pub const MEMBER: u64 = 1;

/// Asks for as much as a manifest may, except where a test says otherwise.
pub const MANIFEST: &str = r#"[plugin]
id = "app.parties.escape"
version = "1.0.0"
api = "1.0"
name = "name"
summary = "summary"
publisher = "Parties"

[limits]
memory-mb = 32
disk-mb = 1
processor-percent = 100
"#;

/// One host for all tests of a file, with time enough for all of them.
pub fn host() -> &'static PluginHost {
    static HOST: OnceLock<PluginHost> = OnceLock::new();
    HOST.get_or_init(new_host)
}

pub fn new_host() -> PluginHost {
    let servers = outside::servers();
    let options = HostOptions {
        memory_mb: 4096,
        processor_percent: 3200,
        in_mbit: 4000,
        out_mbit: 4000,
        allow_addresses: servers.allowed(),
        listen_ports: servers.free.to_vec(),
        authorities: vec![servers.authority.clone()],
        ..HostOptions::default()
    };
    PluginHost::new(&options).expect("the engine starts")
}

/// `plugins/escape`, compiled once for all tests of a file.
pub async fn code() -> Code {
    static CODE: OnceCell<Code> = OnceCell::const_new();
    let compiled = CODE.get_or_init(|| async {
        let compiled = host().compile(escape().to_vec()).await;
        compiled.expect("the plugin compiles")
    });
    compiled.await.clone()
}

/// The place of the folder of a plugin.
pub struct Files(pub TempDir);

impl Drop for Files {
    /// A run that was dropped has its folder open for a moment longer, and
    /// Windows removes no folder that is open.
    fn drop(&mut self) {
        let start = Instant::now();
        let folder = self.0.path();
        while folder.exists()
            && std::fs::remove_dir_all(folder).is_err()
            && start.elapsed() < FOREVER / 10
        {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

/// A plugin that runs, with the page that tells it what to do.
pub struct Escape {
    pub run: Run,
    pub party: Arc<Party>,
    /// Dropped behind the run.
    pub files: Files,
    pub log: Arc<Log>,
    done: mpsc::UnboundedReceiver<Done>,
    answers: HashMap<u64, Vec<String>>,
    /// The status lines that came while something else was waited for.
    pub statuses: Vec<(u64, Option<ActivityStatus>)>,
}

impl Escape {
    /// One with the manifest of the tests.
    pub async fn start() -> Self {
        Self::start_with(MANIFEST, |_| {}).await
    }

    /// One with this manifest, and with whatever else is changed.
    pub async fn start_with(manifest: &str, change: impl FnOnce(&mut Start)) -> Self {
        let mut escape = Self::start_in(host(), code().await, manifest, change);
        escape.open_page(1, 1).await;
        escape
    }

    /// The same plugin again in the folder this one leaves.
    pub async fn again(mut self) -> Self {
        self.run.stop();
        self.ended().await;
        let folder = self.folder();
        let mut next = Self::start_with(MANIFEST, |start| start.files = folder).await;
        next.files = self.files;
        next
    }

    /// One that runs in this host and has no page yet.
    pub fn start_in(
        host: &PluginHost,
        code: Code,
        manifest: &str,
        change: impl FnOnce(&mut Start),
    ) -> Self {
        let manifest = Manifest::parse(manifest).expect("a manifest");
        let files = Files(TempDir::new().expect("a folder"));
        let (party, done) = Party::new();
        let mut start = Start::new(code, manifest, files.0.path().join("files"), party.clone());
        change(&mut start);
        let log = Arc::clone(&start.log);
        let run = host.start(start).expect("the plugin starts");
        Self {
            run,
            party,
            files,
            log,
            done,
            answers: HashMap::new(),
            statuses: Vec::new(),
        }
    }

    /// Starts an activity if it is not there, and opens a page of it.
    pub async fn open_page(&mut self, activity: u64, view: u64) {
        // It may run already.
        let _ = self.run.line().activity_started(new_activity(activity));
        self.run
            .line()
            .view_opened(new_view(activity, view))
            .expect("room");
    }

    /// Tells the plugin something from a page.
    pub fn tell(&self, view: u64, text: &str) {
        let told = self
            .run
            .line()
            .view_message(view, MEMBER, text.to_owned().into());
        told.unwrap_or_else(|error| panic!("{text}: {error}"));
    }

    /// Tells the plugin something and waits until it took the message.
    pub async fn begin(&self, text: &str) {
        let before = self.credits();
        self.tell(1, text);
        let start = Instant::now();
        while self.credits() == before {
            assert!(start.elapsed() < FOREVER, "{text}: it takes nothing");
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    }

    /// How many messages of pages it took.
    pub fn credits(&self) -> usize {
        self.party.credits.lock().expect("the credits").len()
    }

    /// What the plugin does next in the party that no page is told.
    pub async fn next(&mut self) -> Done {
        let next = tokio::time::timeout(FOREVER, self.done.recv());
        next.await.expect("in time").expect("the plugin runs")
    }

    /// What the plugin sends to this page next.
    pub async fn answer(&mut self, view: u64) -> String {
        loop {
            let waiting = self.answers.entry(view).or_default();
            if !waiting.is_empty() {
                return waiting.remove(0);
            }
            let next = tokio::select! {
                biased;
                done = self.done.recv() => done.expect("the party is there"),
                end = self.run.ended() => panic!("the plugin ended: {end:?}"),
                () = tokio::time::sleep(FOREVER) => panic!("no answer"),
            };
            match next {
                Done::Sent { views, data } => {
                    let text = String::from_utf8(data).expect("the plugin writes text");
                    for view in views {
                        self.answers.entry(view).or_default().push(text.clone());
                    }
                }
                Done::Status(activity, status) => self.statuses.push((activity, status)),
                _ => {}
            }
        }
    }

    /// Tells the plugin something from the first page and waits for what came
    /// of it.
    pub async fn ask(&mut self, text: &str) -> String {
        self.tell(1, text);
        self.answer(1).await
    }

    /// Asks one thing after another and compares the answers.
    pub async fn expect(&mut self, answers: &[(&str, &str)]) {
        for (text, expected) in answers {
            let answer = self.ask(text).await;
            assert_eq!(&answer, expected, "{text}");
        }
    }

    /// Waits for its end, and answers how long that took.
    pub async fn ended(&mut self) -> (End, Duration) {
        let start = Instant::now();
        let end = tokio::time::timeout(FOREVER, self.run.ended()).await;
        (end.expect("it ends"), start.elapsed())
    }

    /// The folder of the plugin.
    pub fn folder(&self) -> std::path::PathBuf {
        self.files.0.path().join("files")
    }

    /// The lines of the log.
    pub fn lines(&self) -> Vec<String> {
        self.log.lines().into_iter().map(|line| line.text).collect()
    }
}

/// The reason of a plugin that failed.
pub fn reason(end: &End) -> String {
    match end {
        End::Failed(failure) => failure.to_string(),
        other => panic!("it did not fail: {other:?}"),
    }
}

pub fn new_activity(id: u64) -> Activity {
    Activity {
        id,
        channel: CHANNEL,
        started_by: MEMBER,
        resumed: false,
    }
}

pub fn command(id: u64) -> Command {
    Command {
        id,
        channel: CHANNEL,
        room: None,
        activity: None,
        member: member(MEMBER),
        name: "deal".into(),
        arguments: String::new(),
    }
}

pub fn new_view(activity: u64, id: u64) -> View {
    View {
        id,
        activity,
        member: member(MEMBER),
        language: "en".into(),
    }
}

pub fn member(id: u64) -> Member {
    Member {
        id,
        name: format!("member-{id}"),
    }
}

/// Bytes and number of everything in a folder. Every file is asked itself:
/// what the folder says about it can be old on NTFS.
pub fn contents(folder: &Path) -> (u64, u64) {
    let (mut bytes, mut entries) = (0, 0);
    for entry in std::fs::read_dir(folder).expect("the folder") {
        let entry = entry.expect("an entry");
        let metadata = std::fs::symlink_metadata(entry.path()).expect("its metadata");
        entries += 1;
        if metadata.is_dir() {
            let (inner, more) = contents(&entry.path());
            bytes += inner;
            entries += more;
        } else {
            bytes += metadata.len();
        }
    }
    (bytes, entries)
}
