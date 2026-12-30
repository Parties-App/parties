//! Streams the host reads that go straight to ones the host writes, with no
//! code of the plugin in between that could be interrupted.

use std::sync::Arc;
use std::time::{Duration, Instant};

use parties_plugin_host::{End, Failure, Patience};

use crate::common::{Escape, MANIFEST};

/// What a loaded machine may add to a wait.
const SLACK: Duration = Duration::from_secs(2);

const PATIENCE: Patience = Patience {
    hanging: Duration::from_millis(700),
    stopping: Duration::from_millis(700),
};

/// A plugin that copies a file with nothing in it for seconds: to other files
/// or to the standard output.
async fn copying(to: &str) -> Escape {
    let manifest = MANIFEST.replace("disk-mb = 1", "disk-mb = 1024");
    let mut escape = Escape::start_with(&manifest, |start| start.patience = PATIENCE).await;
    // Many reads at once for the log, and room for two copies of the file.
    let count = if to == "output" { 50 } else { 2 };
    let sparse = format!("file 3 set-size large {}", 300 * 1024 * 1024);
    escape.expect(&[(&sparse, "ok")]).await;
    escape
        .begin(&format!("file 3 pipe large {to} {count}"))
        .await;
    escape
}

#[tokio::test]
async fn what_is_copied_arrives() {
    let mut some = b"first line\n".to_vec();
    some.resize(200_000, b'z');
    some.extend_from_slice(b"\nlast line\n");
    let mut escape = Escape::start_with(MANIFEST, |start| {
        std::fs::create_dir_all(&start.files).expect("a folder");
        std::fs::write(start.files.join("some"), &some).expect("a file");
    })
    .await;
    escape
        .expect(&[
            ("file 3 pipe some copy 3", "ok 3"),
            ("file 3 pipe some output 1", "ok 1"),
        ])
        .await;
    let read = |name: &str| std::fs::read(escape.folder().join(name)).expect("a file");
    for copy in ["copy-0", "copy-1", "copy-2"] {
        assert_eq!(read(copy), some, "{copy}");
    }
    let lines = escape.lines();
    assert_eq!(lines.len(), 3);
    assert_eq!((&*lines[0], &*lines[2]), ("first line", "last line"));
}

#[tokio::test]
async fn a_copy_does_not_keep_the_plugin_from_being_ended() {
    for to in ["output", "copy"] {
        let mut escape = copying(to).await;
        escape.run.stop();
        let (end, took) = escape.ended().await;
        assert_eq!(end, End::CutOff, "{to}");
        assert!(took < PATIENCE.stopping + SLACK, "{to}: {took:?}");
    }
}

#[tokio::test]
async fn a_plugin_that_only_copies_is_hanging() {
    for to in ["output", "copy"] {
        let mut escape = copying(to).await;
        escape.tell(1, "say hello");
        let (end, took) = escape.ended().await;
        assert_eq!(end, End::Failed(Failure::Hanging), "{to}");
        assert!(took < PATIENCE.hanging + SLACK, "{to}: {took:?}");
    }
}

#[tokio::test]
async fn a_copy_ends_with_the_run() {
    for to in ["output", "copy"] {
        let Escape {
            run,
            party,
            files: _files,
            ..
        } = copying(to).await;
        let start = Instant::now();
        drop(run);
        // The plugin has it for as long as anything of it is there.
        while Arc::strong_count(&party) > 1 {
            assert!(start.elapsed() < SLACK, "{to}");
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }
}
