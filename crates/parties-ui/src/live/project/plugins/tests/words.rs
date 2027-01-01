//! The line under the name, what a plugin uses, and where it works.

use parties_proto::v2::{ChannelKind, PluginState, PluginUsage};

use super::*;
use crate::live::project::plugins::channels_dialog;
use crate::live::testing::{GENERAL, channel, table};
use crate::model::PluginDialog;

#[test]
fn the_lines_under_the_name_say_what_is_known() {
    // A summary may have no full stop: nothing of ours follows it.
    let lines = [
        (
            "Plays a round",
            "Harbour Works",
            "Version 1.2.0, made by Harbour Works.",
        ),
        ("Plays a round", "", "Version 1.2.0"),
        ("", "Harbour Works", "Version 1.2.0, made by Harbour Works."),
        ("", "", "Version 1.2.0"),
    ];
    for (summary, publisher, version) in lines {
        let (_, detail) = owner(|info| {
            summary.clone_into(&mut info.summary);
            publisher.clone_into(&mut info.publisher);
        });
        assert_eq!(
            (detail.summary.as_str(), detail.version.as_str()),
            (summary, version)
        );
    }
    let (_, detail) = owner(|info| info.version.clear());
    assert_eq!(detail.version, "");
}

/// Before the server has read a package it has no name, no summary and no
/// capabilities to give.
#[test]
fn a_plugin_that_was_not_read_goes_by_its_id() {
    let states = [
        PluginState::Checking,
        PluginState::Unreadable,
        PluginState::InstallAgain,
    ];
    for state in states {
        let (row, detail) = owner(|info| {
            info.state = state as i32;
            info.name.clear();
            info.summary.clear();
            info.publisher.clear();
        });
        assert_eq!((row.name.as_str(), detail.name.as_str()), (MUSIC, MUSIC));
        assert_eq!(
            (detail.summary.as_str(), detail.version.as_str()),
            ("", "Version 1.2.0")
        );
        assert_eq!(detail.abilities, None);
        // The server refuses every channel of such a plugin.
        assert!(!detail.channels_open, "{state:?}");
        let at_rest = state == PluginState::Checking;
        assert_eq!(detail.removes, Some(!at_rest), "{state:?}");
    }
}

#[test]
fn what_it_uses_is_said_as_far_as_the_server_knows() {
    let megabytes = |count: u64| count * 1024 * 1024;
    let uses = |memory: Option<u64>, files: Option<u64>| {
        let (_, detail) = owner(|info| {
            info.usage = memory.map(|memory| PluginUsage {
                memory,
                ..PluginUsage::default()
            });
            info.folder_size = files;
        });
        detail.uses
    };
    let (memory, files) = (Some(megabytes(41)), Some(megabytes(2)));
    let both = "41.0 MB of memory now, and 2.0 MB of files.";
    assert_eq!(uses(memory, files), both);
    assert_eq!(uses(memory, None), "41.0 MB of memory now.");
    assert_eq!(uses(None, files), "2.0 MB of files.");
    assert_eq!(uses(None, None), crate::msg::plugins_uses_unknown());
    assert_ne!(uses(None, Some(0)), uses(None, None));
}

/// A party with so many rooms, the first with the id 1, and "general".
fn rooms(count: u64) -> Sources {
    let mut sources = with_plugins(true);
    let rooms = (1..=count).map(|id| v2::Channel {
        position: u32::try_from(id).unwrap(),
        ..channel(id, ChannelKind::Voice, &format!("Room {id}"))
    });
    let text = channel(GENERAL * 1000, ChannelKind::Text, "general");
    data(&mut sources).channels = table(rooms.chain([text]).collect(), |one| one.id);
    sources
}

fn works_in(sources: &Sources, channels: Vec<u64>, elsewhere: bool) -> String {
    let mut plugin = listed(MUSIC, "Music");
    plugin.info.channel_ids = channels;
    plugin.info.works_elsewhere = elsewhere;
    let page = page_of(sources, vec![plugin]);
    page.chosen.expect("a plugin").channels
}

#[test]
fn up_to_three_channels_are_named() {
    let sources = rooms(500);
    let names = |channels: &[u64]| works_in(&sources, channels.to_vec(), false);
    assert_eq!(names(&[]), "In no channel");
    assert_eq!(names(&[1]), "Room 1");
    assert_eq!(names(&[2, 1]), "Room 1 and Room 2");
    assert_eq!(names(&[1, 2, 3]), "Room 1, Room 2 and Room 3");
    assert_eq!(names(&[1, 2, 3, 4]), "Room 1, Room 2 and 2 more");
    let all: Vec<u64> = (1..=500).collect();
    assert_eq!(names(&all), "Room 1, Room 2 and 498 more");
    // One that the party does not have any more is not counted.
    assert_eq!(names(&[1, 9999]), "Room 1");

    let elsewhere = |channels: &[u64]| works_in(&sources, channels.to_vec(), true);
    assert_eq!(elsewhere(&[]), "Only in channels you do not see");
    assert_eq!(elsewhere(&[1]), "Room 1, and others you do not see");
}

#[test]
fn the_dialog_has_the_channels_the_plugin_can_work_in() {
    let sources = rooms(2);
    let text = GENERAL * 1000;
    let offered = |kinds: &[i32], on: &[u64]| {
        let mut plugin = listed(MUSIC, "Music");
        plugin.info.channel_kinds = kinds.to_vec();
        plugin.info.channel_ids = on.to_vec();
        plugin.info.works_elsewhere = true;
        let party = &sources.sessions[0].data;
        let PluginDialog::Channels(dialog) = channels_dialog(party, &plugin.info, None, &[]) else {
            panic!("the dialog of the channels");
        };
        assert!(dialog.elsewhere);
        let rows = dialog.channels.into_iter();
        rows.map(|row| (row.name, row.on)).collect::<Vec<_>>()
    };
    let row = |name: &str, on: bool| (name.to_owned(), on);
    let voice = [ChannelKind::Voice as i32];
    let rooms = [row("Room 1", true), row("Room 2", false)];
    assert_eq!(offered(&voice, &[1]), rooms);
    assert_eq!(offered(&[], &[1]), rooms);
    // A kind this version does not know offers nothing by itself.
    assert_eq!(offered(&[4242], &[1]), rooms);
    let both = [ChannelKind::Voice as i32, ChannelKind::Text as i32];
    assert_eq!(offered(&both, &[]).len(), 3);
    // Where it works already it can be turned off, whatever it says.
    assert_eq!(offered(&voice, &[text])[2], row("general", true));
}
