//! Folders inside of each other. How deep they lie has a bound, so that
//! nothing the host does with them takes long.

use std::path::Path;
use std::time::{Duration, Instant};

use parties_plugin_host::limits::{MAX_FOLDER_DEPTH, MAX_MOVED_ENTRIES};
use parties_plugin_host::{End, Patience};

use crate::common::{Escape, MANIFEST, reason};

const VERSIONS: [&str; 2] = ["2", "3"];
const TOO_DEEP: &str = "refused name-too-long";
/// What a loaded machine may add to a wait.
const SLACK: Duration = Duration::from_secs(2);
/// Counting many folders at the start takes a loaded machine a while, and only
/// then does the plugin take what waits for it.
const PATIENCE: Patience = Patience {
    hanging: Duration::from_secs(10),
    stopping: Duration::from_millis(700),
};

/// The path of so many folders inside of each other.
fn chain(depth: usize) -> String {
    vec!["a"; depth].join("/")
}

/// Folders inside of each other with another one beside each.
fn plant_chain(folder: &Path, depth: usize) {
    let mut within = folder.to_owned();
    for _ in 0..depth {
        std::fs::create_dir_all(within.join("beside")).expect("a folder");
        within.push("a");
        std::fs::create_dir(&within).expect("a folder");
    }
}

/// A plugin with as many folders inside of each other as there may be.
async fn with_chain() -> Escape {
    Escape::start_with(MANIFEST, |start| {
        plant_chain(&start.files, MAX_FOLDER_DEPTH);
    })
    .await
}

async fn expect(escape: &mut Escape, version: &str, answers: &[(String, &str)]) {
    for (what, expected) in answers {
        let answer = escape.ask(&format!("file {version} {what}")).await;
        assert_eq!(&answer, expected, "{version} {what}");
    }
}

#[tokio::test]
async fn no_folder_is_made_deeper_than_it_may_lie() {
    for version in VERSIONS {
        let mut escape = Escape::start().await;
        let made = (1..=MAX_FOLDER_DEPTH).map(|depth| (format!("folder {}", chain(depth)), "ok"));
        expect(&mut escape, version, &made.collect::<Vec<_>>()).await;
        let deepest = chain(MAX_FOLDER_DEPTH);
        let refused = [
            (format!("folder {deepest}/more"), TOO_DEEP),
            (format!("folder {deepest}/./more/"), TOO_DEEP),
            // However it is written, this is one that fits.
            (format!("folder {deepest}/../more"), "ok"),
            // A file has a place in the deepest one.
            (format!("set-size {deepest}/file 1"), "ok"),
        ];
        expect(&mut escape, version, &refused).await;
        // And so has whatever is there after a restart.
        let mut escape = escape.again().await;
        expect(&mut escape, version, &refused[..2]).await;
    }
}

#[tokio::test]
async fn no_folder_is_moved_deeper_than_what_is_in_it_may_lie() {
    let (last, before) = (chain(MAX_FOLDER_DEPTH - 1), chain(MAX_FOLDER_DEPTH - 2));
    for version in VERSIONS {
        let mut escape = with_chain().await;
        let moves = [
            ("folder box".to_owned(), "ok"),
            ("folder box/in".to_owned(), "ok"),
            (format!("rename box {last}/box"), TOO_DEEP),
            (format!("rename box {before}/box"), "ok"),
            // What was in it lies deeper too now.
            (format!("folder {before}/box/in/more"), TOO_DEEP),
            (format!("folder {before}/box/more"), "ok"),
            (
                format!("rename {before}/box/in {before}/box/more/in"),
                TOO_DEEP,
            ),
            // Back outside there is room again.
            (format!("rename {before}/box box"), "ok"),
            ("folder box/in/more".to_owned(), "ok"),
            ("folder box/in/more/yet".to_owned(), "ok"),
            // A folder that is gone is no place, and one with its name is new.
            ("remove-folder box/in/more/yet".to_owned(), "ok"),
            (format!("folder {last}/yet"), "ok"),
            (format!("folder {last}/yet/in"), TOO_DEEP),
        ];
        expect(&mut escape, version, &moves).await;
        let mut escape = escape.again().await;
        escape.expect(&[("say hello", "say hello")]).await;
    }
}

/// Windows moves no folder that is open.
#[cfg(unix)]
#[tokio::test]
async fn an_open_folder_that_was_moved_is_as_deep_as_it_lies_now() {
    let mut escape = with_chain().await;
    let (last, before) = (chain(MAX_FOLDER_DEPTH - 1), chain(MAX_FOLDER_DEPTH - 2));
    let moves = [
        ("folder one".to_owned(), "ok"),
        ("folder two".to_owned(), "ok"),
        (format!("move-open one {before}/one in"), "ok"),
        (format!("move-open two {last}/two in"), TOO_DEEP),
        (format!("folder {before}/one/in/more"), TOO_DEEP),
    ];
    expect(&mut escape, "2", &moves).await;
}

/// Only a user with a right of its own makes links on Windows.
#[cfg(unix)]
#[tokio::test]
async fn a_link_makes_no_folder_less_deep() {
    for version in VERSIONS {
        let mut escape = with_chain().await;
        let last = chain(MAX_FOLDER_DEPTH - 1);
        let made = [
            (format!("symlink {last} short"), "ok"),
            ("folder short/one".to_owned(), "ok"),
            ("folder short/one/more".to_owned(), TOO_DEEP),
            ("folder box".to_owned(), "ok"),
            ("folder box/in".to_owned(), "ok"),
            ("rename box short/box".to_owned(), TOO_DEEP),
        ];
        expect(&mut escape, version, &made).await;
    }
}

#[tokio::test]
async fn a_folder_with_much_in_it_is_not_moved_further_in() {
    for version in VERSIONS {
        let mut escape = Escape::start_with(MANIFEST, |start| {
            for (name, count) in [
                ("full", MAX_MOVED_ENTRIES),
                ("fuller", MAX_MOVED_ENTRIES + 1),
            ] {
                let folder = start.files.join(name);
                std::fs::create_dir_all(&folder).expect("a folder");
                for index in 0..count {
                    std::fs::write(folder.join(index.to_string()), "").expect("a file");
                }
            }
        })
        .await;
        let moves = [
            ("folder box".to_owned(), "ok"),
            ("rename full box/full".to_owned(), "ok"),
            (
                "rename fuller box/fuller".to_owned(),
                "refused cross-device",
            ),
            // Where it lies as deep as before nothing has to be counted.
            ("rename fuller fullest".to_owned(), "ok"),
        ];
        expect(&mut escape, version, &moves).await;
    }
}

/// The host, and nobody else, can have put them there.
#[tokio::test]
async fn a_plugin_does_not_start_with_folders_that_lie_too_deep() {
    // Whoever removes the folders again has all of these open at once.
    const DEPTH: usize = 2 * MAX_FOLDER_DEPTH;
    let mut escape = Escape::start_with(MANIFEST, |start| plant_chain(&start.files, DEPTH)).await;
    let (end, took) = escape.ended().await;
    let reason = reason(&end);
    assert!(
        reason.ends_with("folders in it lie in each other more than 32 deep"),
        "{reason}"
    );
    assert!(took < SLACK, "{took:?}");
}

/// Chains of folders with one beside each. Counting them all with every move
/// kept the thread of a plugin for seconds, and nothing could end it.
#[tokio::test]
async fn deep_folders_keep_nobody_waiting() {
    const CHAINS: usize = 100;
    let mut escape = Escape::start_with(MANIFEST, |start| {
        start.patience = PATIENCE;
        for index in 0..CHAINS {
            let folder = start.files.join(format!("chain-{index}"));
            plant_chain(&folder, MAX_FOLDER_DEPTH - 1);
        }
    })
    .await;
    escape.expect(&[("say hello", "say hello")]).await;
    let begun = Instant::now();
    for index in 0..10 {
        let moves = [
            (format!("rename chain-{index} moved-{index}"), "ok"),
            (format!("rename moved-{index} chain-20/in"), TOO_DEEP),
            (format!("rename moved-{index}/a out-{index}"), "ok"),
            (format!("rename out-{index} moved-{index}/a"), "ok"),
        ];
        expect(&mut escape, "2", &moves).await;
    }
    let took = begun.elapsed();
    assert!(took < SLACK, "{took:?}");
    escape.begin("strain loop").await;
    escape.run.stop();
    let (end, took) = escape.ended().await;
    assert_eq!(end, End::CutOff);
    assert!(took < PATIENCE.stopping + SLACK, "{took:?}");
    // Nothing interrupts the counting at the start: how long that takes on a
    // machine as busy as this one is now.
    let folder = escape.folder();
    let start = async || {
        Escape::start_with(MANIFEST, |start| {
            start.files.clone_from(&folder);
            start.patience = PATIENCE;
        })
        .await
    };
    let begun = Instant::now();
    let mut calm = start().await;
    calm.expect(&[("say hello", "say hello")]).await;
    let counted = begun.elapsed();
    calm.run.stop();
    calm.ended().await;
    // Asked to end while they are still counted, it takes no longer than that
    // and what every plugin has to end in.
    let mut again = start().await;
    again.run.stop();
    let (_, took) = again.ended().await;
    assert!(took < counted + PATIENCE.stopping + SLACK, "{took:?}");
}
