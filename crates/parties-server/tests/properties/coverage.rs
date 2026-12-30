//! What the generator reaches: every kind of request, both carried out and
//! refused.

use std::collections::BTreeMap;

use parties_server::gate::{RequestKind, served_by_connection};
use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::{Config, TestRunner};

use super::{op, run};

/// How often each kind of request was carried out and refused.
#[derive(Default)]
pub struct Coverage {
    /// By the name of the request kind.
    pub carried_out: BTreeMap<&'static str, u32>,
    pub refused: BTreeMap<&'static str, u32>,
    pub logins: (u32, u32),
}

#[test]
fn the_generator_reaches_every_kind_of_request_both_ways() {
    let mut runner = TestRunner::deterministic();
    let strategy = prop::collection::vec(op(), 80..120);
    let mut carried_out: BTreeMap<&'static str, u32> = BTreeMap::new();
    let mut refused: BTreeMap<&'static str, u32> = BTreeMap::new();
    let mut logins = (0, 0);
    for _ in 0..100 {
        let ops = strategy
            .new_tree(&mut runner)
            .expect("a sequence")
            .current();
        let coverage = run(&ops);
        for (kind, count) in coverage.carried_out {
            *carried_out.entry(kind).or_default() += count;
        }
        for (kind, count) in coverage.refused {
            *refused.entry(kind).or_default() += count;
        }
        logins.0 += coverage.logins.0;
        logins.1 += coverage.logins.1;
    }
    assert!(
        logins.0 > 20 && logins.1 > 5,
        "logins admitted and refused: {logins:?}"
    );
    let mut missing = Vec::new();
    for &kind in RequestKind::ALL {
        if served_by_connection(kind) {
            continue;
        }
        let name = kind.name();
        let done = carried_out.get(name).copied().unwrap_or(0);
        let not_done = refused.get(name).copied().unwrap_or(0);
        if done == 0 {
            missing.push(format!(
                "{name} was never carried out (refused {not_done} times)"
            ));
        }
        // These cannot be refused: they act on the session itself or list
        // what the member may see, and nothing they carry can be wrong.
        if matches!(
            kind,
            RequestKind::ListKeys | RequestKind::LeaveVoice | RequestKind::ListJoinCodes
        ) {
            continue;
        }
        if not_done == 0 {
            missing.push(format!(
                "{name} was never refused (carried out {done} times)"
            ));
        }
    }
    assert!(missing.is_empty(), "{missing:#?}");
}

/// The configuration of the property test: `cases` sequences, or as many as
/// `PROPTEST_CASES` says, for a longer hunt. No file of failures is written
/// into the source tree.
pub fn config(cases: u32) -> Config {
    let cases = std::env::var("PROPTEST_CASES")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(cases);
    Config {
        cases,
        failure_persistence: None,
        ..Config::default()
    }
}
