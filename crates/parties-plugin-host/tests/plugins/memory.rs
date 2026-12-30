//! What the server takes while plugins do their worst.

use std::process::Command;

use parties_plugin_host::limits::NETWORK_MEMORY;

use crate::common::outside::{Names, SECRET_NAME, outside, servers};
use crate::common::{Escape, MANIFEST, contents};

const MIB: u64 = 1024 * 1024;

/// The memory of this process that is in the machine, as the system says it.
fn resident() -> u64 {
    let id = std::process::id().to_string();
    let output = if cfg!(windows) {
        let filter = format!("PID eq {id}");
        Command::new("tasklist")
            .args(["/FI", &filter, "/FO", "CSV", "/NH"])
            .output()
    } else {
        Command::new("ps").args(["-o", "rss=", "-p", &id]).output()
    };
    let output = output.expect("the system tells").stdout;
    let output = String::from_utf8_lossy(&output).into_owned();
    // The last field, "123,456 K", in whatever way the system writes numbers.
    let last = output.trim().rsplit("\",\"").next().expect("a field");
    let digits: String = last.chars().filter(char::is_ascii_digit).collect();
    digits.parse::<u64>().expect("a number") * 1024
}

/// Says to the process that it is the one that is measured.
const ALONE: &str = "PARTIES_PLUGIN_HOST_ALONE";

/// Runs a test once more in a process of its own, for the other tests take
/// memory as well.
fn measure_alone(name: &str) {
    let this = std::env::current_exe().expect("the path of the tests");
    let output = Command::new(this)
        .args(["--exact", name, "--nocapture"])
        .env(ALONE, "1")
        .output()
        .expect("the tests run");
    let said = String::from_utf8_lossy(&output.stdout).into_owned();
    let errors = String::from_utf8_lossy(&output.stderr);
    // Why it failed comes first, for a long text is cut where it is shown.
    assert!(output.status.success(), "{errors}{said}");
    assert!(said.contains("1 passed"), "{said}");
}

#[tokio::test]
async fn the_host_stays_within_its_bounds() {
    if std::env::var_os(ALONE).is_none() {
        return measure_alone("memory::the_host_stays_within_its_bounds");
    }
    let mut warm = Escape::start().await;
    warm.expect(&[("say hello", "say hello")]).await;
    drop(warm);
    let before = resident();

    // What each may hold beside its 32 MiB: 16 MiB for lists, and what waits
    // for it.
    let attacks: [(&str, &[&str]); 8] = [
        ("memory", &["strain memory 1000"]),
        ("timers", &["strain timers 500", "strain memory 1000"]),
        ("files", &["strain files 1000", "strain memory 1000"]),
        ("lists", &["strain lists 1000", "strain memory 1000"]),
        (
            "newer lists",
            &["strain newer-lists 1000", "strain memory 1000"],
        ),
        ("tasks", &["strain tasks 256", "strain memory 1000"]),
        (
            "log",
            &["strain print 20000 1000", "strain print 1 9000000"],
        ),
        (
            "writing",
            &["file 2 append big 9000000", "file 3 append big 9000000"],
        ),
    ];
    for (name, attack) in attacks {
        let mut escape = Escape::start_with(MANIFEST, |start| {
            std::fs::create_dir_all(&start.files).expect("a folder");
            for index in 0..2000 {
                let file = start.files.join(format!("{index}-{}", "n".repeat(100)));
                std::fs::write(file, "").expect("a file");
            }
        })
        .await;
        for text in attack {
            let _ = escape.ask(text).await;
        }
        let taken = resident().saturating_sub(before);
        assert!(taken < (32 + 16 + 16) * MIB, "{name}: {} MiB", taken / MIB);
        assert!(contents(&escape.folder()).0 <= MIB, "{name}");
        escape.run.stop();
        escape.ended().await;
    }
}

/// What a plugin says when an attack is there.
enum Says {
    Word(&'static str),
    /// So many datagrams wait, and this became of the others. It takes a while
    /// to send them all, in which the line lets a few through.
    Waiting(usize, &'static str),
}

impl Says {
    fn check(&self, name: &str, answer: &str) {
        match self {
            Self::Word(word) => assert_eq!(answer, *word, "{name}"),
            Self::Waiting(most, others) => {
                let count = answer
                    .split(' ')
                    .nth(1)
                    .and_then(|count| count.parse().ok());
                let is_so = count.is_some_and(|count| (most * 3 / 4..=*most).contains(&count));
                assert!(is_so && answer.ends_with(others), "{name}: {answer}");
            }
        }
    }
}

#[tokio::test]
async fn the_network_stays_within_its_bounds() {
    if std::env::var_os(ALONE).is_none() {
        return measure_alone("memory::the_network_stays_within_its_bounds");
    }
    let limits = "[limits]\nconnections = 128";
    let manifest = MANIFEST.replace("[limits]", limits);
    let network = r#"["*", "udp://*:*"]"#;
    let manifest = format!("{manifest}\n[capabilities]\nnetwork = {network}\n");
    let secret = format!("https://{SECRET_NAME}:{}", servers().secret.port());
    let path = "p".repeat(8000);
    // As many as there may be of what is waited for: a request with a body
    // takes most of a place among [`MAX_TASK_ENTRIES`], and a socket less.
    let unsent = format!("net post unsent {secret}/{path} 165");
    // Nobody listens to what they say, nor do they listen themselves.
    let posts = |count: u32| format!("net post many {secret}/deaf{path} {count} 2000");
    let echo = servers().echo_udp;
    let datagrams =
        |sockets: u32, each: u32| format!("net 3 datagrams {echo} {sockets} {each} 60000");
    // As long as they may be, where somebody might want to know them later.
    let words =
        |how: &str, count: u32, rest: &str| format!("net leave words {how} {count} 1900000{rest}");
    let silent = format!(" {secret}/silent");
    // Each with what it answers when all of that is there.
    let attacks: [(&str, &[(String, Says)]); 6] = [
        ("requests", &[(unsent, Says::Word("165"))]),
        (
            "words behind bodies",
            &[(words("behind", 80, &silent), Says::Word("80"))],
        ),
        (
            "words about bodies",
            &[(words("about", 100, ""), Says::Word("100"))],
        ),
        ("connections", &[(posts(80), Says::Word("80"))]),
        // Two of each socket at most.
        (
            "datagrams",
            &[(datagrams(128, 3), Says::Waiting(256, "out-of-memory"))],
        ),
        (
            "every place",
            &[
                (posts(64), Says::Word("64")),
                (datagrams(64, 1), Says::Waiting(64, "wait 0 refused")),
            ],
        ),
    ];
    let start = async || {
        let outside = outside(&Names::new(&[(SECRET_NAME, &["127.0.0.1"])]));
        Escape::start_with(&manifest, move |start| start.outside = outside).await
    };
    let mut warm = start().await;
    warm.ask(&format!("net get {secret}/")).await;
    drop(warm);
    let before = resident();
    for (name, attack) in attacks {
        println!("{name}");
        let mut escape = start().await;
        for (text, expected) in attack {
            expected.check(name, &escape.ask(text).await);
        }
        let taken = resident().saturating_sub(before);
        println!("{name}: {} KiB of {}", taken / 1024, NETWORK_MEMORY / 1024);
        // The other side is in this process as well.
        assert!(taken < NETWORK_MEMORY as u64, "{name}: {taken} bytes");
        escape.run.stop();
        escape.ended().await;
    }
}
