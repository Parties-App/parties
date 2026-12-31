//! Memory, tasks, open files, the processor and the log.

use std::time::{Duration, Instant};

use parties_plugin_api::Manifest;
use parties_plugin_host::limits::{KEPT_OPEN_FILES, MAX_OPEN_FILES};
use parties_plugin_host::{End, Failure, HostOptions, PluginHost, Start, StartError};

use crate::common::{Escape, MANIFEST, Party, code, escape, host, reason};

#[tokio::test]
async fn it_gets_the_memory_of_its_manifest_and_no_more() {
    let mut escape = Escape::start().await;
    let answer = escape.ask("strain memory 64").await;
    let got = answer.strip_suffix(" then refused").expect("a refusal");
    let got: u64 = got.parse().expect("a number");
    assert!((28..32).contains(&got), "{got}");
    // Whoever does not ask first breaks off, and the owner reads why.
    escape.tell(1, "strain page 8");
    let (end, _) = escape.ended().await;
    assert!(matches!(end, End::Failed(Failure::Memory(_))), "{end:?}");
    let reason = reason(&end);
    assert!(
        reason.contains("more than its 32 MiB of memory"),
        "{reason}"
    );
}

#[tokio::test]
async fn many_tasks_end_it() {
    // So many more would find room in its memory; 100,000 would not.
    for more in [1500, 100_000] {
        let mut escape = Escape::start().await;
        escape.expect(&[("strain tasks 256", "256")]).await;
        escape.tell(1, &format!("strain tasks {more}"));
        let (end, took) = escape.ended().await;
        let _ = reason(&end);
        assert!(took < Duration::from_secs(10), "{took:?}");
    }
}

#[tokio::test]
async fn many_timers_end_it() {
    for more in [600, 100_000] {
        let mut escape = Escape::start().await;
        escape.expect(&[("strain timers 500", "500")]).await;
        escape.tell(1, &format!("strain timers {more}"));
        let (end, took) = escape.ended().await;
        let _ = reason(&end);
        assert!(took < Duration::from_secs(10), "{took:?}");
    }
}

/// The only test that opens as many files as one plugin may: a process has few
/// on some systems, and the tests share one.
#[tokio::test]
async fn it_has_only_so_many_files_open() {
    const REFUSED: &str = "refused insufficient-memory";
    let most = format!("{MAX_OPEN_FILES} then insufficient-memory");
    let mut escape = Escape::start().await;
    escape.expect(&[("file 2 folder box", "ok")]).await;
    // A stream has its file open for as long as it is there.
    for what in ["files", "streams"] {
        let some = format!("strain {what} {}", MAX_OPEN_FILES / 2);
        let more = format!("strain {what} 100");
        let half = (MAX_OPEN_FILES / 2).to_string();
        escape
            .expect(&[
                (&some, &half),
                (&more, &most),
                (&more, &most),
                ("file 2 set-size new 1", REFUSED),
                ("file 3 set-size new 1", REFUSED),
                ("file 2 list box", REFUSED),
                ("file 3 list box", REFUSED),
                // What opens nothing goes on.
                ("file 2 stat held", "ok 0"),
                ("strain let-go", "ok"),
                ("file 3 set-size new 1", "ok"),
                ("file 3 remove new", "ok"),
            ])
            .await;
    }
}

#[tokio::test]
async fn nobody_takes_all_open_files_from_the_others() {
    const SHARED: usize = 5;
    let options = HostOptions {
        open_files: u32::try_from(2 * KEPT_OPEN_FILES + SHARED).expect("few"),
        processor_percent: 800,
        ..HostOptions::default()
    };
    let host = PluginHost::new(&options).expect("the engine starts");
    let code = host.compile(escape().to_vec()).await.expect("it compiles");
    let mut first = Escape::start_in(&host, code.clone(), MANIFEST, |_| {});
    let mut second = Escape::start_in(&host, code.clone(), MANIFEST, |_| {});
    first.open_page(1, 1).await;
    second.open_page(1, 1).await;
    let refused = |count: usize| format!("{count} then insufficient-memory");
    let most = refused(KEPT_OPEN_FILES + SHARED);
    first.expect(&[("strain files 100", &most)]).await;
    let kept = refused(KEPT_OPEN_FILES);
    second.expect(&[("strain files 100", &kept)]).await;
    // Another one would have no place kept for it.
    let manifest = Manifest::parse(MANIFEST).expect("a manifest");
    let (party, _) = Party::new();
    let start = Start::new(code, manifest, second.folder(), party);
    let third = host.start(start).err().expect("no place");
    assert!(matches!(third, StartError::OpenFiles), "{third}");
    first.expect(&[("strain let-go", "ok")]).await;
    second.expect(&[("strain files 100", &most)]).await;
}

#[tokio::test]
async fn lists_of_folders_are_held_up_to_sixteen_mebibytes() {
    let mut escape = Escape::start_with(MANIFEST, |start| {
        std::fs::create_dir_all(&start.files).expect("a folder");
        for index in 0..2000 {
            let name = format!("{index}-{}", "n".repeat(120));
            std::fs::write(start.files.join(name), "").expect("a file");
        }
    })
    .await;
    for (what, other) in [("lists", "newer-lists"), ("newer-lists", "lists")] {
        let answer = escape.ask(&format!("strain {what} 200")).await;
        let (count, refused) = answer.split_once(" then ").expect("a refusal");
        assert_eq!(refused, "insufficient-memory", "{what}");
        let count: usize = count.parse().expect("a number");
        assert!((10..70).contains(&count), "{what} {count}");
        // Those of the other version count with them, and who lets go gets
        // new ones.
        escape
            .expect(&[
                (&format!("strain {other} 1"), "0 then insufficient-memory"),
                ("strain let-go", "ok"),
                (&format!("strain {what} 5"), "5"),
                ("strain let-go", "ok"),
            ])
            .await;
    }
}

#[tokio::test]
async fn one_call_cannot_hand_over_everything() {
    let mut escape = Escape::start().await;
    escape.expect(&[("strain page 1", "1")]).await;
    escape.tell(1, "strain page 4");
    let (end, _) = escape.ended().await;
    let _ = reason(&end);
}

#[tokio::test]
async fn random_numbers_come_in_small_parts() {
    let mut escape = Escape::start().await;
    escape.expect(&[("strain random 1048576", "1048576")]).await;
    escape.tell(1, "strain random 1048577");
    let (end, _) = escape.ended().await;
    let _ = reason(&end);
}

#[tokio::test]
async fn a_loop_has_its_share_of_the_processor_and_no_more() {
    let manifest = MANIFEST.replace("processor-percent = 100", "processor-percent = 25");
    let mut escape = Escape::start_with(&manifest, |_| {}).await;
    let start = Instant::now();
    let ran = escape.ask("strain run 4000").await;
    let ran: f64 = ran.parse::<f64>().expect("a number") / 1000.0;
    // What it saved up goes first.
    let most = 1.0 + 0.25 * start.elapsed().as_secs_f64();
    assert!(ran < most + 0.2, "{ran} of {most}");
}

#[tokio::test]
async fn a_loop_does_not_hold_up_others() {
    let options = HostOptions {
        processor_percent: 50,
        ..HostOptions::default()
    };
    let host = PluginHost::new(&options).expect("the engine starts");
    let code = host.compile(escape().to_vec()).await.expect("it compiles");
    let mut busy = Vec::new();
    for _ in 0..3 {
        let mut escape = Escape::start_in(&host, code.clone(), MANIFEST, |_| {});
        escape.open_page(1, 1).await;
        escape.tell(1, "strain loop");
        busy.push(escape);
    }
    let mut calm = Escape::start_in(&host, code, MANIFEST, |_| {});
    calm.open_page(1, 1).await;
    calm.expect(&[("say hello", "say hello")]).await;
    let start = Instant::now();
    for _ in 0..10 {
        calm.expect(&[("say hello", "say hello")]).await;
    }
    let each = start.elapsed() / 10;
    assert!(each < Duration::from_millis(500), "{each:?}");
}

#[tokio::test]
async fn it_writes_a_hundred_lines_a_minute_and_a_kibibyte_a_line() {
    let mut escape = Escape::start().await;
    escape.expect(&[("strain print 500 3000", "ok")]).await;
    let lines = escape.lines();
    assert_eq!(lines.len(), 100);
    assert!(lines.iter().all(|line| line.len() == 1024));
    // Why it ended is there nevertheless.
    escape.tell(1, "trap");
    let (end, _) = escape.ended().await;
    assert_eq!(escape.lines().last(), Some(&reason(&end)));
}

#[tokio::test]
async fn compiling_goes_on_after_a_bad_one() {
    let (bad, good) = tokio::join!(host().compile(vec![0; 100]), code());
    assert!(bad.is_err());
    drop(good);
}
