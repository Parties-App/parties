//! What a process takes in memory, measured in one that does nothing else.

use std::process::Command;

/// The memory of this process that is in the machine, as the system says it.
pub fn resident() -> u64 {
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

/// Whether this is the process of its own that is measured.
pub fn is_alone() -> bool {
    std::env::var_os(ALONE).is_some()
}

/// Runs a test once more in a process of its own, for the other tests take
/// memory as well.
pub fn measure_alone(name: &str) {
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
