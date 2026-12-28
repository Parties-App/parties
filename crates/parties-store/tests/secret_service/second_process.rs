//! Tests that need a process, a session bus or a keyring to themselves run
//! again in a second process.

use std::process::Command;

/// Set in the second process of a test, to what the first has to tell it.
pub const SECOND_PROCESS: &str = "PARTIES_TEST_SECOND_PROCESS";

/// A service name no other run and no client uses.
pub fn test_service(what: &str) -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    format!("parties-store-test-{what}-{}-{nanos}", std::process::id())
}

/// This test program again, for the one test called `name`.
pub fn again(name: &str) -> Vec<String> {
    let program = std::env::current_exe().expect("this program");
    let program = program.to_str().expect("a path of text").to_owned();
    vec![
        program,
        "--exact".to_owned(),
        name.to_owned(),
        "--include-ignored".to_owned(),
        "--nocapture".to_owned(),
    ]
}

/// Runs `command` and checks that its one test ran and passed.
pub fn passes(command: &mut Command) {
    let run = command.output().expect("started");
    let said = String::from_utf8_lossy(&run.stdout);
    // A name that fits no test would succeed too.
    assert!(
        run.status.success() && said.contains("1 passed"),
        "{said}\n{}",
        String::from_utf8_lossy(&run.stderr)
    );
    for line in said.lines().filter(|line| line.contains("answered in")) {
        println!("{line}");
    }
}

/// Runs the test called `name` as a second process, with a session bus that
/// knows no program it could start for a name, and with folders of its own.
pub fn on_a_bus_of_its_own(name: &str) {
    on_a_bus_told(name, "none");
}

/// As [`on_a_bus_of_its_own`], and tells the second process `what` to do.
pub fn on_a_bus_told(name: &str, what: &str) {
    let folder = tempfile::tempdir().expect("a directory");
    let config = folder.path().join("bus.conf");
    std::fs::write(
        &config,
        "<busconfig><type>session</type><listen>unix:tmpdir=/tmp</listen>\
         <policy context=\"default\"><allow send_destination=\"*\" eavesdrop=\"true\"/>\
         <allow eavesdrop=\"true\"/><allow own=\"*\"/></policy>\
         </busconfig>",
    )
    .expect("written");
    passes(
        Command::new("dbus-run-session")
            .arg("--config-file")
            .arg(&config)
            .arg("--")
            .args(again(name))
            .env("XDG_RUNTIME_DIR", folder.path())
            .env("XDG_DATA_HOME", folder.path())
            .env(SECOND_PROCESS, what),
    );
}
