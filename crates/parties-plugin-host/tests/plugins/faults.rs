//! A fault of the server that a plugin finds ends the plugin and nothing else.

use std::io;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use parties_plugin_host::limits::{FREE_DISK_KNOWN, KEPT_OPEN_FILES};
use parties_plugin_host::{Code, Disk, End, Failure, HostOptions, PluginHost};

use crate::common::{BREAKS, Escape, MANIFEST, command, escape};

/// A disk that breaks while the books of the folder are locked.
#[derive(Default)]
struct Faulty(AtomicBool);

impl Disk for Faulty {
    fn free(&self, _folder: &Path) -> io::Result<u64> {
        assert!(!self.0.load(Ordering::Relaxed), "{BREAKS}: disk");
        Ok(u64::MAX)
    }
}

/// Where it breaks, and what the plugin does to get there.
const FAULTS: [(&str, &str); 11] = [
    ("members", "party members 1"),
    ("now", "party now"),
    ("send", "say hello"),
    ("status", "party status 1 hello"),
    ("taken", "say hello"),
    ("post", "party post 7 hello"),
    ("play", "sound play 1 mono"),
    ("frame", "sound begin 1"),
    ("sound-end", "sound begin 1"),
    ("disk", "file 2 set-size new 1"),
    ("disk", "file 3 set-size new 1"),
];

/// Starts one that uses all there is before anything breaks.
async fn start(host: &PluginHost, code: Code, disk: Arc<Faulty>) -> Escape {
    let capabilities = "[capabilities]\nchat-post = true\nvoice-play = true";
    let manifest = format!("{MANIFEST}\n{capabilities}\n");
    let mut escape = Escape::start_in(host, code, &manifest, move |start| start.disk = disk);
    escape.open_page(1, 1).await;
    let most = format!("{KEPT_OPEN_FILES} then insufficient-memory");
    escape
        .expect(&[
            ("file 2 set-size full 1048576", "ok"),
            ("strain files 100", &most),
            ("strain let-go", "ok"),
            ("file 2 remove full", "ok"),
        ])
        .await;
    escape
}

#[tokio::test]
async fn a_fault_of_the_server_ends_one_plugin_and_leaves_the_rest_as_it_was() {
    // Room for one plugin: what the last one keeps, the next one misses.
    let options = HostOptions {
        memory_mb: 32,
        disk_mb: 1,
        open_files: u32::try_from(KEPT_OPEN_FILES).expect("few"),
        processor_percent: 100,
        ..HostOptions::default()
    };
    let host = PluginHost::new(&options).expect("the engine starts");
    let code = host.compile(escape().to_vec()).await.expect("it compiles");
    for (place, how) in FAULTS {
        let disk = Arc::new(Faulty::default());
        let mut escape = start(&host, code.clone(), Arc::clone(&disk)).await;
        if place == "disk" {
            // What it said last holds for a moment.
            tokio::time::sleep(FREE_DISK_KNOWN).await;
            disk.0.store(true, Ordering::Relaxed);
        }
        escape.run.line().command(command(1)).expect("room");
        *escape.party.breaks_at.lock().expect("a place") = Some(place);
        escape.tell(1, how);
        let (end, _) = escape.ended().await;
        assert_eq!(end, End::Failed(Failure::Host), "{place}");
        let told = "a fault of the server itself ended the plugin";
        assert_eq!(escape.lines(), [told], "{place}");
        // What nobody will do any more was told, whatever broke.
        let answers = escape.party.answers.lock().expect("the answers").clone();
        assert_eq!(answers, [(1, None)], "{place}");
        // Whoever still holds the run may go on asking it.
        escape.run.line().activity_ended(1);
        escape.run.stop();
    }
    // The compiler goes on too, and what it made works.
    let code = host.compile(escape().to_vec()).await.expect("it compiles");
    drop(start(&host, code, Arc::default()).await);
}
