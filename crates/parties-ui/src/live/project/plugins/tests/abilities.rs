//! "What it may do".

use parties_proto::v2::{PluginAbility as Asked, PluginAbilityKind as Kind, PluginReach};

use super::*;
use crate::live::testing::plugins::ability;
use crate::model::AbilitySign;

const UNKNOWN: &str = "This version of Parties does not know it. Update Parties to approve it.";

fn network(host: &str, below: bool, port: u32, approved: bool) -> Asked {
    Asked {
        network: Some(PluginReach {
            host: host.to_owned(),
            below,
            port,
            ..PluginReach::default()
        }),
        ..ability(Kind::Network, "network", approved)
    }
}

fn commands(names: &[&str]) -> Asked {
    Asked {
        commands: names.iter().map(|name| (*name).to_owned()).collect(),
        ..ability(Kind::Commands, "commands: play", true)
    }
}

/// The rows for these abilities: sign, what, what that means.
fn rows(asked: Vec<Asked>) -> Vec<(AbilitySign, String, String)> {
    let (_, detail) = owner(|info| info.abilities = asked);
    let rows = detail.abilities.expect("the package was read");
    assert!(rows.iter().all(|row| !row.is_new), "{rows:?}");
    rows.into_iter()
        .map(|row| (row.sign, row.what, row.means))
        .collect()
}

#[test]
fn every_capability_has_its_row() {
    use AbilitySign::{Commands, Files, Hear, Internet, Play, Read, Unknown, Write};
    let places = |count: usize| {
        let place = |n| network(&format!("host{n}.example"), false, 0, true);
        (1..=count).map(place).collect::<Vec<_>>()
    };
    let disk = Asked {
        disk: 200 * 1024 * 1024,
        ..ability(Kind::Disk, "disk-mb: 200", true)
    };
    let table = [
        (
            places(1),
            Internet,
            "Reach host1.example on the internet",
            "That one address, and nothing else.",
        ),
        (
            places(3),
            Internet,
            "Reach host1.example and 2 more on the internet",
            "host1.example, host2.example, host3.example. Nothing else.",
        ),
        (
            vec![network("", false, 0, true)],
            Internet,
            "Reach all of the internet",
            "It can send what it knows to anybody.",
        ),
        (
            vec![ability(Kind::VoicePlay, "voice-play", true)],
            Play,
            "Play sound in voice channels",
            "Everybody there hears it. Each sets its volume for themselves.",
        ),
        (
            vec![commands(&["play", "skip", "queue"])],
            Commands,
            "Answer /play, /skip and /queue",
            "It sees what is typed behind these commands, and no other message.",
        ),
        (
            vec![ability(Kind::ChatPost, "chat-post", true)],
            Write,
            "Write in chat",
            "Its messages carry its own name, never that of a member.",
        ),
        (
            vec![ability(Kind::ChatRead, "chat-read", true)],
            Read,
            "Read messages",
            "Only in channels where you turn this on.",
        ),
        (
            vec![ability(Kind::VoiceListen, "voice-listen", true)],
            Hear,
            "Hear what is said",
            "Only in channels where you turn this on. Everybody there sees it.",
        ),
        (
            vec![disk],
            Files,
            "Keep 200.0 MB of files on this server",
            "In its own folder. It sees no others.",
        ),
        (
            vec![Asked {
                kind: 4242,
                ..ability(Kind::Unspecified, "mind-read", true)
            }],
            Unknown,
            "mind-read",
            UNKNOWN,
        ),
    ];
    for (asked, sign, what, means) in table {
        let row = (sign, what.to_owned(), means.to_owned());
        assert_eq!(rows(asked), [row]);
    }
    assert_eq!(rows(Vec::new()), []);
}

#[test]
fn a_place_is_named_with_all_that_it_is() {
    let places = [
        (network("example.org", true, 0, true), "*.example.org"),
        (network("example.org", false, 443, true), "example.org:443"),
        (network("*.example.org", true, 7, true), "*.*.example.org:7"),
        (
            network("2001:db8::1", false, 7800, true),
            "[2001:db8::1]:7800",
        ),
        (network("2001:db8::1", false, 0, true), "2001:db8::1"),
    ];
    for (asked, place) in places {
        let what = format!("Reach {place} on the internet");
        assert_eq!(rows(vec![asked])[0].1, what);
    }
    // The same place in two ways is one place.
    let twice = vec![network("a.example", false, 0, true); 2];
    let what = "Reach a.example on the internet";
    assert_eq!(rows(twice)[0].1, what);
}

#[test]
fn whatever_reaches_every_host_is_said_to_reach_all() {
    let everywhere = [
        vec![network("", false, 443, true)],
        vec![network("", true, 0, true)],
        vec![
            network("a.example", false, 0, true),
            network("", false, 53, true),
        ],
    ];
    for asked in everywhere {
        let rows = rows(asked);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].1, "Reach all of the internet");
    }
}

#[test]
fn an_update_marks_what_was_not_approved() {
    let asked = vec![
        ability(Kind::ChatPost, "chat-post", true),
        network("a.example", false, 0, true),
        network("b.example", false, 0, false),
        ability(Kind::VoicePlay, "voice-play", false),
    ];
    for is_update in [true, false] {
        let (_, detail) = owner(|info| {
            info.is_update = is_update;
            info.abilities.clone_from(&asked);
        });
        let rows = detail.abilities.expect("the package was read");
        let new: Vec<(AbilitySign, bool)> = rows.iter().map(|row| (row.sign, row.is_new)).collect();
        // The places share a row: it is new when one of them is.
        let expected = [
            (AbilitySign::Write, false),
            (AbilitySign::Internet, is_update),
            (AbilitySign::Play, is_update),
        ];
        assert_eq!(new, expected);
    }
}

/// What this version cannot put into words is shown as unknown, and nobody
/// can approve it.
#[test]
fn a_capability_that_says_too_little_is_unknown() {
    use crate::model::{PluginHead, Press};
    let without_place = Asked {
        network: None,
        ..network("", false, 0, false)
    };
    // Not every host, and no host that anybody can see.
    let unseen = network("\u{202e}\u{200b}", false, 0, false);
    let says_too_little = [
        without_place,
        unseen,
        commands(&[]),
        commands(&["\u{202e}"]),
    ];
    for asked in says_too_little {
        let (_, detail) = owner(|info| {
            info.state = v2::PluginState::NeedsApproval as i32;
            info.abilities = vec![asked.clone()];
        });
        let rows = detail.abilities.expect("the package was read");
        assert_eq!(rows[0].sign, AbilitySign::Unknown, "{asked:?}");
        assert_eq!(rows[0].means, UNKNOWN);
        let PluginHead::Approve { press, .. } = detail.head else {
            panic!("a button: {:?}", detail.head);
        };
        assert_eq!(press, Press::Rests, "{asked:?}");
    }
}
