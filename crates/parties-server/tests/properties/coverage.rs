//! What the generator reaches: every kind of request, both carried out and
//! refused, and whatever can happen to an activity, a page or a command on its
//! way.

use std::collections::BTreeMap;

use parties_proto::v2::PageEndReason;
use parties_server::gate::{RequestKind, served_by_connection};
use parties_server::ids::ActivityId;
use parties_server::plugins::KeptActivity;
use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::{Config, TestRunner};

use super::common::Harness;
use super::common::playing::{HeldPage, LeftOpen};
use super::{Op, run, steps};

/// How often each kind of request was carried out and refused.
#[derive(Default)]
pub struct Coverage {
    /// By the name of the request kind.
    pub carried_out: BTreeMap<&'static str, u32>,
    pub refused: BTreeMap<&'static str, u32>,
    pub logins: (u32, u32),
    /// How many steps something happened in while activities ran, while pages
    /// were open, or while commands waited for their answer.
    happened: BTreeMap<&'static str, u32>,
}

/// What a step can happen to.
pub struct Before {
    activities: BTreeMap<ActivityId, KeptActivity>,
    commands: Vec<LeftOpen>,
    pages: Vec<HeldPage>,
    given_up: usize,
}

impl Before {
    pub fn of(h: &Harness) -> Self {
        Self {
            activities: h.durable().activities.clone(),
            commands: h.commands_under_way(),
            pages: h.open_pages(),
            given_up: h.plugins.given_up.len(),
        }
    }
}

/// What has to happen in the hundred sequences, and how often at least.
const HAPPENS: [(&str, u32); 13] = [
    ("an activity runs", 2000),
    ("the server starts again", 20),
    ("the host takes the owner away", 20),
    ("a plugin is off", 5),
    ("a plugin is removed", 5),
    ("a plugin fails for good", 5),
    ("a channel is gone", 5),
    ("an activity ends", 50),
    ("a command waits", 100),
    ("a run ends that owes an answer", 10),
    ("a page is open", 1000),
    ("a page is over", 20),
    ("a page restarts", 5),
];

impl Coverage {
    /// What a step did to what was there before it.
    pub fn happened_to(&mut self, before: &Before, op: &Op, h: &Harness) {
        let mut happened = |what: &'static str, did: bool| {
            *self.happened.entry(what).or_default() += u32::from(did);
        };
        happened("a command waits", !before.commands.is_empty());
        let mut open = before.commands.iter();
        let is_given_up = open.any(|open| h.is_given_up(open));
        happened("a run ends that owes an answer", is_given_up);
        happened("a page is open", !before.pages.is_empty());
        for (what, reason) in [
            ("a page is over", PageEndReason::Over),
            ("a page restarts", PageEndReason::Restarted),
        ] {
            let mut pages = before.pages.iter();
            happened(what, pages.any(|page| page.end() == Some(reason)));
        }
        let there = &before.activities;
        if there.is_empty() {
            return;
        }
        let d = h.durable();
        let of = |is_it: &dyn Fn(&KeptActivity) -> bool| there.values().any(is_it);
        happened("an activity runs", true);
        happened("the server starts again", matches!(op, Op::Restart));
        happened("the host takes the owner away", matches!(op, Op::Disown));
        let is_off = |one: &KeptActivity| {
            let plugin = d.plugins.get(&one.plugin);
            plugin.is_some_and(|plugin| !plugin.enabled)
        };
        happened("a plugin is off", of(&is_off));
        let is_removed = |one: &KeptActivity| !d.plugins.contains_key(&one.plugin);
        happened("a plugin is removed", of(&is_removed));
        let given_up = h.plugins.given_up.len() > before.given_up;
        happened("a plugin fails for good", given_up);
        let is_gone = |one: &KeptActivity| !d.channels.contains_key(&one.channel);
        happened("a channel is gone", of(&is_gone));
        let is_over = |one: &KeptActivity| !d.activities.contains_key(&one.id);
        happened("an activity ends", of(&is_over));
    }
}

#[test]
fn the_generator_reaches_every_kind_of_request_both_ways() {
    let mut runner = TestRunner::deterministic();
    let strategy = steps(80..120);
    let mut carried_out: BTreeMap<&'static str, u32> = BTreeMap::new();
    let mut refused: BTreeMap<&'static str, u32> = BTreeMap::new();
    let mut logins = (0, 0);
    let mut happened: BTreeMap<&'static str, u32> = BTreeMap::new();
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
        for (what, count) in coverage.happened {
            *happened.entry(what).or_default() += count;
        }
        logins.0 += coverage.logins.0;
        logins.1 += coverage.logins.1;
    }
    assert!(
        logins.0 > 20 && logins.1 > 5,
        "logins admitted and refused: {logins:?}"
    );
    for (what, least) in HAPPENS {
        assert!(happened[what] >= least, "{what}: {happened:?}");
    }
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
