use std::pin::{Pin, pin};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::task::{Context, Poll, Waker};

use tempfile::TempDir;
use tokio::sync::Notify;

use self::straight::{CALLS, Call, When, component};
use super::*;
use crate::commands::Commands;
use crate::files::SystemDisk;
use crate::host::{HostOptions, PluginHost};
use crate::meter::lock;
use crate::queues::{Credit, Queues};
use crate::run::Inbox;
use crate::sounds::Sounds;
use crate::stage::Stage;
use crate::world::*;

#[path = "../../../tests/common/straight.rs"]
mod straight;

/// A party of nobody, which counts how often it is asked for the time.
#[derive(Default)]
struct Empty {
    asked: AtomicU32,
    /// What ends while it says the time, once.
    ends: Mutex<Option<(Engine, Arc<Slice>)>>,
}

#[async_trait]
impl World for Empty {
    async fn members(&self, _: Vec<MemberId>) -> Vec<Member> {
        Vec::new()
    }

    async fn channels(&self) -> Vec<Channel> {
        Vec::new()
    }

    async fn in_voice(&self, _: ChannelId) -> Vec<Member> {
        Vec::new()
    }

    async fn allowed(&self, _: MemberId, _: ChannelId, _: Right) -> bool {
        false
    }

    async fn has_role_of(&self, _: MemberId, _: &str) -> RoleAnswer {
        RoleAnswer::No
    }

    async fn setting(&self, _: &str) -> Option<Value> {
        None
    }

    async fn start_activity(&self, _: ChannelId, _: MemberId) -> Result<ActivityId, StartError> {
        Err(StartError::NoSuchChannel)
    }

    async fn set_status(&self, _: ActivityId, _: Option<ActivityStatus>) {}

    async fn end_activity(&self, _: ActivityId) {}

    async fn send(&self, _: Vec<ViewId>, _: Vec<u8>) {}

    async fn set_picture(&self, _: ActivityId, _: String, _: Option<Vec<u8>>) {}

    fn now_ms(&self) -> u64 {
        self.asked.fetch_add(1, Ordering::Relaxed);
        if let Some((engine, slice)) = lock(&self.ends).take() {
            engine.increment_epoch();
            slice.end();
        }
        0
    }

    fn taken(&self, _: Credit) {}

    fn command_answered(&self, _: CommandId, _: Option<Result<PluginText, PluginText>>) {}

    async fn post(&self, _: ChannelId, _: String) -> Result<u64, PostError> {
        Err(PostError::NoSuchChannel)
    }

    async fn delete_post(&self, _: u64) -> Result<(), PostError> {
        Err(PostError::NoSuchChannel)
    }

    fn sound_started(&self, _: NewSound) -> Result<(), PlayError> {
        Err(PlayError::NoSuchActivity)
    }

    fn sound_frame(&self, _: ActivityId, _: SoundId, _: Vec<i16>) {}

    fn sound_ended(&self, _: SoundEnd) {}
}

/// A plugin that is not begun, in a host whose clock does not run.
struct Still {
    store: Store<Plugin>,
    shared: Arc<Shared>,
    world: Arc<Empty>,
    slice: Arc<Slice>,
    _folder: TempDir,
}

fn still(host: &PluginHost) -> Still {
    let path = TempDir::new().expect("a folder");
    let world = Arc::new(Empty::default());
    let memory = Arc::new(Memory::new(32 * 1024 * 1024));
    let now = Instant::now();
    let shared = Arc::new(Shared {
        inbox: Mutex::new(Inbox {
            queues: Queues::new(now),
            stage: Stage::new(Arc::clone(&memory), now),
            sounds: Sounds::default(),
            commands: Commands::default(),
            reader: None,
            stop_at: None,
            abandoned: false,
        }),
        changed: Notify::new(),
        status: Notify::new(),
        due: Notify::new(),
        log: Arc::default(),
        deeds: Arc::default(),
        world: world.clone(),
    });
    let places = Arc::new(host.open_places(1).expect("places"));
    let quota = Quota {
        bytes: 0,
        entries: 0,
    };
    let folder = Folder::open(
        path.path().to_path_buf(),
        quota,
        host.disk_place(),
        Arc::clone(&places),
        Arc::new(SystemDisk),
    );
    let reach = Reach::new(
        Vec::new(),
        host.network.clone(),
        Outside::default(),
        places,
        Arc::clone(&shared.log),
    );
    let plugin = Plugin::new(
        path.path(),
        folder.expect("it is empty"),
        reach,
        memory,
        Capabilities::default(),
        Vec::new(),
        Arc::clone(&shared),
    );
    let slice = Arc::new(Slice::default());
    let plugin = plugin.expect("it has a folder");
    Still {
        store: store(&host.engine, plugin, Arc::clone(&slice)),
        shared,
        world,
        slice,
        _folder: path,
    }
}

/// Lets it go on until it gives the thread back.
fn poll<F: Future>(work: Pin<&mut F>) -> Poll<F::Output> {
    work.poll(&mut Context::from_waker(Waker::noop()))
}

/// How often it gives the thread back until it is through.
fn turns(still: Still, code: Code) -> usize {
    let mut work = pin!(execute(still.store, code, still.shared));
    let mut turns = 0;
    loop {
        match poll(work.as_mut()) {
            Poll::Pending => turns += 1,
            Poll::Ready(came) => {
                assert!(matches!(came, Ok(Ok(()))), "{came:?}");
                return turns;
            }
        }
    }
}

async fn compiled(host: &PluginHost, what: &Call, times: usize, when: When) -> Code {
    let code = host.compile(component(what, times, when)).await;
    code.expect(what.name)
}

/// The clock does not run here, so whatever wasmtime looks at by itself says
/// that there is time. Only what looks at the slice says something else.
#[tokio::test]
async fn whatever_a_plugin_calls_gives_back_a_slice_that_is_over() {
    const TIMES: usize = 5;
    let host = PluginHost::new(&HostOptions::default()).expect("it starts");
    for what in &CALLS {
        for when in [When::Starting, When::Running, When::Hearing] {
            if when == When::Starting && !what.starts {
                continue;
            }
            let call = format!("{} {when:?}", what.name);
            let code = compiled(&host, what, TIMES, when).await;
            assert_eq!(turns(still(&host), code.clone()), 0, "{call}");
            let over = still(&host);
            over.slice.end();
            let turns_of_all = turns(over, code);
            // What is around the calls does it as well.
            let none = still(&host);
            none.slice.end();
            let turns_of_none = turns(none, compiled(&host, what, 0, when).await);
            assert!(turns_of_all >= turns_of_none + TIMES, "{call}");
        }
    }
}

/// So the work of one call lies between two looks, and not that of two.
#[tokio::test]
async fn a_slice_that_is_over_ends_before_the_host_does_anything() {
    let host = PluginHost::new(&HostOptions::default()).expect("it starts");
    let [time, ..] = &CALLS;
    let code = compiled(&host, time, 1, When::Running).await;
    let still = still(&host);
    let (world, slice) = (still.world, still.slice);
    let mut work = pin!(execute(still.store, code, still.shared));
    slice.end();
    // One for what it says before.
    for _ in 0..2 {
        assert!(poll(work.as_mut()).is_pending());
        assert_eq!(world.asked.load(Ordering::Relaxed), 0);
    }
    slice.begin();
    assert!(poll(work.as_mut()).is_ready());
    assert_eq!(world.asked.load(Ordering::Relaxed), 1);
}

/// Says the time twice, and goes round a few times behind that.
const TWICE_AND_ON: Call = Call {
    name: "twice and on",
    ready: "",
    call: "(drop (call $now)) (drop (call $now))
        (local.set $two (i32.const 0))
        (loop $again
            (local.set $two (i32.add (local.get $two) (i32.const 1)))
            (br_if $again (i32.lt_u (local.get $two) (i32.const 3))))",
    starts: true,
};

/// Both the calls and the code between them look, and one slice ends for one
/// of them only.
#[tokio::test]
async fn a_slice_that_ended_at_a_call_does_not_end_again_behind_it() {
    let host = PluginHost::new(&HostOptions::default()).expect("it starts");
    let code = compiled(&host, &TWICE_AND_ON, 1, When::Running).await;
    let still = still(&host);
    let (world, slice) = (still.world, still.slice);
    *lock(&world.ends) = Some((host.engine.clone(), Arc::clone(&slice)));
    let mut work = pin!(execute(still.store, code, still.shared));
    assert!(poll(work.as_mut()).is_pending());
    // Not before the first call, and not behind the second.
    assert_eq!(world.asked.load(Ordering::Relaxed), 1);
    slice.begin();
    assert!(poll(work.as_mut()).is_ready());
    assert_eq!(world.asked.load(Ordering::Relaxed), 2);
}
