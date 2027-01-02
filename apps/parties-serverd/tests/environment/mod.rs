//! The variables the server reads. The environment of whoever runs the tests
//! must not change what a server under test does, so each starts without them.

use std::cell::RefCell;
use std::path::PathBuf;

use parties_serverd::config;

pub const SERVER_VARIABLES: [&str; 9] = [
    "PARTIES_PORT",
    "PARTIES_PUBLIC_ADDRESS",
    "PARTIES_PUBLIC_PORT",
    "PARTIES_PLUGINS_INCLUDED",
    "PARTIES_DATA_DIR",
    "PARTIES_OWNER_KEY",
    "PARTIES_LOG_LEVEL",
    "PARTIES_METRICS_LISTEN",
    "PARTIES_CRASH_REPORTS",
];

#[test]
fn every_variable_the_server_asks_for_is_taken_away() {
    let asked = RefCell::new(Vec::new());
    let note = |name: &str| {
        asked.borrow_mut().push(name.to_owned());
        None
    };
    config::parse("", None, note, None, Some(PathBuf::from("data"))).expect("the defaults");
    let mut asked = asked.into_inner();
    asked.sort_unstable();
    asked.dedup();
    let mut taken_away = SERVER_VARIABLES;
    taken_away.sort_unstable();
    assert_eq!(asked, taken_away);
}
