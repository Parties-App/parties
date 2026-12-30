//! What the server takes while plugins do their worst.

use std::process::Command;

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

/// Runs this test once more in a process of its own, for the other tests take
/// memory as well.
fn measure_alone() {
    let name = "memory::the_host_stays_within_its_bounds";
    let this = std::env::current_exe().expect("the path of the tests");
    let output = Command::new(this)
        .args(["--exact", name, "--nocapture"])
        .env(ALONE, "1")
        .output()
        .expect("the tests run");
    let said = String::from_utf8_lossy(&output.stdout).into_owned();
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{said}{errors}");
    assert!(said.contains("1 passed"), "{said}");
}

#[tokio::test]
async fn the_host_stays_within_its_bounds() {
    if std::env::var_os(ALONE).is_none() {
        return measure_alone();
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
