//! The mark that plugins run, while writing it takes long.

use std::future::pending;

use tokio::join;

use super::*;

/// How long a file is tried that cannot be written.
const TRYING: Duration = Duration::from_secs(1);

fn slow(writes_for: Duration, unwritable: usize) -> Fake {
    Fake {
        writes_for,
        unwritable: Arc::new(Mutex::new(unwritable)),
        ..Fake::default()
    }
}

/// It would run without the mark: if it ended the server then, that end would
/// not count.
#[tokio::test(start_paused = true)]
async fn one_that_begins_while_the_mark_is_taken_away_sets_it_again_first() {
    let fake = slow(TRYING, 0);
    let mark = Mark::default();
    let first = mark.one_more();
    assert_eq!(mark.set(&fake, pending()).await, Some(Ok(())));
    drop(first);
    let begins = async {
        sleep(TRYING / 2).await;
        let _second = mark.one_more();
        assert_eq!(mark.set(&fake, pending()).await, Some(Ok(())));
        note(&fake.happened, "begins".to_owned());
    };
    let (is_clear, ()) = join!(mark.clear(&fake), begins);
    assert!(is_clear);
    let happened = fake.happened.lock().expect("the list");
    let happened: Vec<_> = happened.iter().map(|(what, _)| &what[..]).collect();
    let order = ["running true", "running false", "running true", "begins"];
    assert_eq!(happened, order);
}

/// The first that begins tries for a second, and the others wait for it. Those
/// that are turned off meanwhile do not try as well, one after the other.
#[tokio::test(start_paused = true)]
async fn many_that_wait_for_a_mark_nobody_can_write_do_not_hold_up_the_end() {
    let many: Vec<String> = (0..32).map(|n| format!("org.example.a{n}")).collect();
    let wanted: Vec<_> = many.iter().map(|name| (&name[..], 1, 0)).collect();
    // Turned off before the end, and on until then.
    for turned_off in [true, false] {
        let stage = Stage::of(slow(TRYING, usize::MAX));
        stage.want(runs(&wanted)).await;
        if turned_off {
            stage.want(runs(&[])).await;
        }
        let begin = Instant::now();
        let happened = stage.stop().await;
        assert!(begin.elapsed() <= TRYING, "{:?}", begin.elapsed());
        let tried = happened.iter().filter(|what| *what == "running true");
        assert_eq!(tried.count(), 1, "{happened:?}");
        assert!(happened.contains(&"stopping".to_owned()), "{happened:?}");
    }
}

/// It gets onto the disk although nobody wants the plugin any more.
#[tokio::test(start_paused = true)]
async fn a_mark_for_one_that_was_turned_off_while_it_was_written_is_taken_away() {
    let stage = Stage::of(slow(TRYING, 0));
    stage.want(runs(&[(MUSIC, 1, 0)])).await;
    stage.want(runs(&[])).await;
    sleep(3 * TRYING).await;
    assert_eq!(stage.since(), ["running true", "running false"]);
    stage.stop().await;
}

/// What it says of the plugins is written with the end, once more.
#[tokio::test(start_paused = true)]
async fn the_end_does_not_wait_for_a_note() {
    let long = Duration::from_secs(1000);
    let stage = Stage::of(slow(long, 0));
    stage.want(runs(&[(MUSIC, 1, 0)])).await;
    sleep(long).await;
    stage.want(runs(&[])).await;
    sleep(ENDING).await;
    let happened = stage.since();
    assert_eq!(happened.last().map(String::as_str), Some("running false"));
    let end = timeout(TRYING, stage.stop()).await;
    assert_eq!(end.expect("it ends at once"), ["stopping"]);

    let stage = Stage::of(slow(long, 0));
    let settled = PluginRuns {
        settled: true,
        ..runs(&[])
    };
    stage.want(settled).await;
    assert_eq!(stage.since(), ["settled"]);
    let end = timeout(TRYING, stage.stop()).await;
    assert_eq!(end.expect("it ends at once"), ["stopping settled"]);
}
