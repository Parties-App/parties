use std::cell::Cell;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::mpsc;
use std::time::SystemTime;

use parties_plugin_api::Package;
use parties_store::{Keystore, MemoryKeystore, Timestamp};
use parties_testkit::TestPlugin;
use parties_transport::handshake::client::ClientInfo;

use super::*;
use crate::cache::MIN_CACHE_BYTES;
use crate::cache::files::Folder;
use crate::cache::seal::tests::keys;
use crate::cache::tests::TempDir;
use crate::limits::PART_WORK_AT_ONCE;
use crate::parts::{PartKind, PartStore, SessionSlots};

/// A platform whose clock a test sets, in seconds.
#[derive(Default)]
struct Clock {
    seconds: AtomicI64,
    keystore: MemoryKeystore,
}

impl PlatformServices for Clock {
    fn keystore(&self) -> &dyn Keystore {
        &self.keystore
    }

    fn client_info(&self) -> ClientInfo {
        ClientInfo::default()
    }

    fn now(&self) -> Timestamp {
        Timestamp::from_unix_millis(self.seconds.load(Ordering::Relaxed) * 1000)
    }
}

struct Desk {
    clock: Arc<Clock>,
    pictures: Arc<PictureStore>,
    folder: TempDir,
}

impl Desk {
    fn new(name: &str) -> Self {
        let folder = TempDir::new(name);
        let disk = DiskCache::in_folder(folder.path().to_owned(), MIN_CACHE_BYTES);
        Self {
            clock: Arc::default(),
            pictures: Arc::new(PictureStore::new(Some(Arc::new(disk)))),
            folder,
        }
    }

    fn disk(&self) -> &Arc<DiskCache> {
        self.pictures.disk.as_ref().expect("it has one")
    }

    fn reading(&self, name: &PartName, slot: Option<&Arc<PartSlot>>) -> Reading {
        let platform: Arc<Clock> = Arc::clone(&self.clock);
        Reading {
            name: name.clone(),
            slot: slot.map(Arc::downgrade),
            keeper: Keeper {
                disk: Some((Arc::clone(self.disk()), Arc::new(keys(1)))),
                pictures: Arc::clone(&self.pictures),
                session: SessionId(1),
                platform,
            },
        }
    }

    /// When the file of a part says that it was used last.
    fn used(&self, name: &PartName) -> u64 {
        let entry = keys(1).entry(Kind::Plugin, &PictureHash::new(name.sha512));
        let file = Folder::new(self.folder.path().to_owned()).path(&entry);
        let about = file.metadata().expect("it is kept");
        let used = about.modified().expect("a time");
        let used = used.duration_since(SystemTime::UNIX_EPOCH);
        used.expect("after 1970").as_secs()
    }
}

/// A part of a plugin with a picture.
fn part(kind: PartKind) -> (PartName, Bytes) {
    let package = TestPlugin::new("org.example.dice", "1.0.0").with_picture("ace.png", 1000, 1);
    let package = Package::read(&package.pack()).expect("a package");
    let parts = package.parts();
    let part = match kind {
        PartKind::Assets => parts.assets.as_ref().expect("a picture"),
        _ => &parts.face,
    };
    let name = PartName {
        plugin: "org.example.dice".to_owned(),
        kind,
        sha512: *part.sha512(),
    };
    (name, Bytes::copy_from_slice(part.bytes()))
}

/// So many times it is wanted, and then not any more.
fn wanted_for(times: u32) -> impl Fn() -> bool {
    let left = Cell::new(times);
    move || {
        let is_wanted = left.get() > 0;
        left.set(left.get().saturating_sub(1));
        is_wanted
    }
}

fn wanted() -> (watch::Sender<bool>, Wanted) {
    let (stop, stopped) = watch::channel(false);
    let waiting = None;
    (stop, Wanted { stopped, waiting })
}

#[test]
fn what_nobody_wants_any_more_is_not_kept() {
    let desk = Desk::new("unwanted");
    let (name, bytes) = part(PartKind::Face);
    // Before the first step, before it is unpacked and before it is written.
    for steps in 0..3 {
        let reading = desk.reading(&name, None);
        let end = reading.run(Some(bytes.clone()), wanted_for(steps));
        assert!(matches!(end, PartEnd::Stopped), "after {steps} steps");
        assert_eq!(desk.disk().usage().files(), 0);
    }
    // One that is no part would be found out in the second step.
    let end = desk
        .reading(&name, None)
        .run(Some(Bytes::from_static(b"no part")), wanted_for(1));
    assert!(matches!(end, PartEnd::Stopped));
    let end = desk
        .reading(&name, None)
        .run(Some(bytes), wanted_for(u32::MAX));
    assert!(matches!(end, PartEnd::Here(_)));
    assert_eq!(desk.disk().usage().files(), 1);

    // The assets nobody waits for have no slot any more.
    let (name, bytes) = part(PartKind::Assets);
    let all = PartStore::default().slots;
    let slot = SessionSlots::default().take(&all, "cards", PartKind::Assets);
    let slot = slot.expect("a slot");
    let reading = desk.reading(&name, Some(&slot));
    drop(slot);
    let end = reading.run(Some(bytes), wanted_for(u32::MAX));
    assert!(matches!(end, PartEnd::Stopped));
}

/// Fetching a part may take a quarter of an hour, and what was used last goes
/// last.
#[test]
fn a_part_is_used_when_it_is_kept_and_not_when_it_was_asked_for() {
    let desk = Desk::new("used");
    let (name, bytes) = part(PartKind::Face);
    let (asked, came) = (1_800_000_000, 1_800_001_000);
    desk.clock.seconds.store(asked, Ordering::Relaxed);
    let reading = desk.reading(&name, None);
    desk.clock.seconds.store(came, Ordering::Relaxed);
    let end = reading.run(Some(bytes), || true);
    assert!(matches!(end, PartEnd::Here(_)));
    assert_eq!(desk.used(&name), 1_800_001_000);
}

/// The next piece of work begins when this one has ended, so it has not ended
/// before.
#[tokio::test]
async fn work_that_is_stopped_is_waited_for() {
    let (stop, wanted) = wanted();
    let (begun, has_begun) = mpsc::channel();
    let (goes_on, may_go_on) = mpsc::channel::<()>();
    let work = move |is_wanted: &dyn Fn() -> bool| {
        begun.send(()).expect("somebody listens");
        may_go_on.recv().expect("it goes on");
        assert!(!is_wanted());
        PartEnd::Stopped
    };
    let running = tokio::spawn(blocking(Arc::new(Semaphore::new(1)), wanted, work));
    let has_begun = tokio::task::spawn_blocking(move || has_begun.recv());
    has_begun.await.expect("it ends").expect("it begins");
    stop.send_replace(true);
    // Whatever would end without it has every chance to.
    for _ in 0..100 {
        tokio::task::yield_now().await;
    }
    assert!(!running.is_finished());
    goes_on.send(()).expect("it waits");
    assert!(matches!(running.await, Ok(PartEnd::Stopped)));
}

#[tokio::test]
async fn so_many_parts_are_worked_on_at_once_in_all_sessions() {
    let at_once = PictureStore::new(None).parts.work;
    let (begun, has_begun) = mpsc::channel();
    let mut going = Vec::new();
    let mut start = |mark: usize| {
        let (stop, wanted) = wanted();
        let (goes_on, may_go_on) = mpsc::channel::<()>();
        let begun = begun.clone();
        let running = tokio::spawn(blocking(Arc::clone(&at_once), wanted, move |_| {
            begun.send(mark).expect("somebody listens");
            may_go_on.recv().expect("it goes on");
            PartEnd::NotKept
        }));
        going.push((stop, goes_on, running));
    };
    (0..PART_WORK_AT_ONCE + 2).for_each(&mut start);
    let mut has_begun = has_begun;
    for _ in 0..PART_WORK_AT_ONCE {
        let next = tokio::task::spawn_blocking(move || (has_begun.recv(), has_begun));
        let (mark, back) = next.await.expect("it ends");
        assert!(mark.expect("it begins") < PART_WORK_AT_ONCE);
        has_begun = back;
    }
    assert_eq!(at_once.available_permits(), 0);
    // One that waits for its turn ends at once when it is not wanted.
    let (stop, _, running) = going.pop().expect("the last");
    stop.send_replace(true);
    assert!(matches!(running.await, Ok(PartEnd::Stopped)));
    assert!(has_begun.try_recv().is_err());
    for (_stop, goes_on, running) in going {
        goes_on.send(()).expect("it waits, or will");
        assert!(matches!(running.await, Ok(PartEnd::NotKept)));
    }
    assert_eq!(has_begun.try_recv(), Ok(PART_WORK_AT_ONCE));
}

/// A part that ends the reader is not fetched again and again.
#[tokio::test]
async fn a_reader_that_panics_is_a_failure_that_lasts() {
    let (_stop, wanted) = wanted();
    let at_once = Arc::new(Semaphore::new(1));
    let end = blocking(Arc::clone(&at_once), wanted, |_| panic!("on purpose")).await;
    assert!(matches!(end, PartEnd::Failed(PartError::Broken)));
    assert_eq!(at_once.available_permits(), 1);
}
