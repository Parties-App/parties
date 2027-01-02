use parties_identity::{Host, SigningKey};
use parties_proto::limits::MAX_ACTIVITY_STATUS_CHARS;
use parties_proto::v2::event::Body;
use parties_proto::v2::plugin_text::Kind;
use parties_proto::v2::{AuthOk, Event, PluginPart, PluginText, Ready};
use parties_store::PartyAddress;

use super::*;
use crate::state::EventFault;

const MUSIC: &str = "org.example.music";
const ROOM: u64 = 50;

fn plugin(id: &str, version: &str) -> Plugin {
    Plugin {
        id: id.to_owned(),
        version: version.to_owned(),
        face: Some(PluginPart {
            size: 1,
            sha512: vec![7; 64].into(),
        }),
        ..Plugin::default()
    }
}

fn status(text: &str) -> ActivityStatus {
    ActivityStatus {
        text: Some(PluginText {
            kind: Some(Kind::Plain(text.to_owned())),
        }),
        progress: None,
    }
}

fn activity(id: u64, line: Option<&str>) -> Activity {
    Activity {
        id,
        plugin_id: MUSIC.to_owned(),
        channel_id: ROOM,
        started_by: 8,
        status: line.map(status),
    }
}

fn snapshot(plugins: Vec<Plugin>, activities: Vec<Activity>) -> Ready {
    Ready {
        channels: vec![v2::Channel {
            id: ROOM,
            ..v2::Channel::default()
        }],
        plugins,
        activities,
        ..Ready::default()
    }
}

fn uses(state: &mut SessionState, features: &[&str]) {
    let features: Vec<String> = features.iter().map(ToString::to_string).collect();
    state.use_features(&features);
}

fn session(plugins: Vec<Plugin>, activities: Vec<Activity>) -> SessionState {
    let address = PartyAddress::new(Host::parse("voice.example.org").expect("a host"), 7800);
    let mut state = SessionState::new(
        SigningKey::from_seed(&[1; 32]).public_key(),
        address.expect("an address"),
        None,
        snapshot(plugins, activities),
        &AuthOk::default(),
    );
    uses(&mut state, &["plugins"]);
    state
}

fn send(state: &mut SessionState, body: Body) -> Result<Vec<Change>, EventFault> {
    let mut changes = Vec::new();
    let event = Event {
        seq: state.seq + 1,
        body: Some(body),
    };
    state.apply(event, &mut changes).map(|()| changes)
}

fn runs(plugin: Plugin) -> Body {
    Body::PluginChanged(v2::PluginChanged {
        plugin: Some(plugin),
    })
}

fn starts(activity: Activity) -> Body {
    Body::ActivityStarted(v2::ActivityStarted {
        activity: Some(activity),
        party_time_ms: 1,
    })
}

fn updates(id: u64, status: Option<ActivityStatus>) -> Body {
    Body::ActivityUpdated(v2::ActivityUpdated {
        activity_id: id,
        status,
        party_time_ms: 1,
    })
}

fn upserted(activity: Activity) -> Change {
    Change::Activity(Row::Upserted(activity.id, Arc::new(activity)))
}

#[test]
fn an_activity_starts_changes_its_line_and_ends() {
    let mut state = session(
        vec![plugin(MUSIC, "1.0.0")],
        vec![activity(1, Some("one song"))],
    );
    assert_eq!(state.plugins.running[MUSIC].version, "1.0.0");
    let there = state.plugins.activities.get(1).expect("it was there");
    assert_eq!(**there, activity(1, Some("one song")));

    let started = send(&mut state, starts(activity(2, None)));
    assert_eq!(started, Ok(vec![upserted(activity(2, None))]));
    let updated = send(&mut state, updates(2, Some(status("a song"))));
    assert_eq!(updated, Ok(vec![upserted(activity(2, Some("a song")))]));
    let same = send(&mut state, updates(2, Some(status("a song"))));
    assert_eq!(same, Ok(vec![]), "nothing changed");
    let gone = send(&mut state, updates(2, None));
    assert_eq!(gone, Ok(vec![upserted(activity(2, None))]));
    assert_eq!(send(&mut state, updates(3, None)), Ok(vec![]));

    let ended = |id| {
        Body::ActivityEnded(v2::ActivityEnded {
            activity_id: id,
            ended_by: 0,
        })
    };
    let end = send(&mut state, ended(2));
    assert_eq!(end, Ok(vec![Change::Activity(Row::Removed(2))]));
    assert_eq!(send(&mut state, ended(2)), Ok(vec![]), "it is gone");
    assert_eq!(state.plugins.activities.ids().collect::<Vec<_>>(), [1]);
}

#[test]
fn whoever_ended_an_activity_is_told_with_what_it_was() {
    let mut state = session(
        vec![plugin(MUSIC, "1.0.0")],
        vec![activity(1, Some("one song"))],
    );
    let by_8 = |activity_id| {
        Body::ActivityEnded(v2::ActivityEnded {
            activity_id,
            ended_by: 8,
        })
    };
    let told = Change::ActivityEnded {
        activity: Arc::new(activity(1, Some("one song"))),
        by: 8,
    };
    let end = send(&mut state, by_8(1));
    assert_eq!(end, Ok(vec![told, Change::Activity(Row::Removed(1))]));
    assert_eq!(send(&mut state, by_8(1)), Ok(vec![]), "it is gone");
}

#[test]
fn a_second_snapshot_takes_the_place_of_the_first() {
    let other = "org.example.other";
    let mut state = session(vec![plugin(MUSIC, "1.0.0")], vec![activity(1, None)]);
    let ready = snapshot(vec![plugin(other, "2.0.0")], vec![activity(2, None)]);
    state.install(ready, &AuthOk::default());
    uses(&mut state, &["plugins"]);
    assert_eq!(state.plugins.running.keys().collect::<Vec<_>>(), [other]);
    assert_eq!(state.plugins.activities.ids().collect::<Vec<_>>(), [2]);
    state.install(snapshot(vec![], vec![]), &AuthOk::default());
    assert!(state.plugins.running.is_empty());
    assert!(state.plugins.activities.is_empty());
}

/// It answers no request about them either.
#[test]
fn a_server_that_offers_no_plugins_has_none_whatever_it_says() {
    let mut state = session(vec![plugin(MUSIC, "1.0.0")], vec![activity(1, None)]);
    assert!(state.plugins.offered && !state.reports.taken);
    let clock = state.plugins.time.clone();
    let ready = snapshot(vec![plugin(MUSIC, "1.0.0")], vec![activity(1, None)]);
    state.install(ready, &AuthOk::default());
    uses(&mut state, &["time-travel", "reports"]);
    assert!(state.reports.taken);
    // The clock is the session's, which goes on.
    let nothing = Plugins {
        time: clock,
        ..Plugins::default()
    };
    assert_eq!(state.plugins, nothing);
    assert!(!state.plugins.offered);
    for said in [
        runs(plugin(MUSIC, "1.0.0")),
        starts(activity(2, None)),
        updates(2, None),
    ] {
        assert_eq!(send(&mut state, said), Ok(vec![]));
    }
    assert_eq!(state.plugins, nothing);
}

#[test]
fn a_channel_takes_its_activities_with_it_and_a_plugin_that_stops_does_not() {
    let mut state = session(vec![plugin(MUSIC, "1.0.0")], vec![activity(1, None)]);
    let removed = Body::PluginRemoved(v2::PluginRemoved {
        plugin_id: MUSIC.to_owned(),
    });
    assert_eq!(send(&mut state, removed.clone()), Ok(vec![Change::Plugins]));
    assert_eq!(send(&mut state, removed), Ok(vec![]), "it is gone");
    assert!(state.plugins.running.is_empty());
    assert_eq!(state.plugins.activities.len(), 1, "it may come back");

    let newer = runs(plugin(MUSIC, "1.1.0"));
    assert_eq!(send(&mut state, newer.clone()), Ok(vec![Change::Plugins]));
    assert_eq!(send(&mut state, newer), Ok(vec![]), "nothing changed");
    assert_eq!(state.plugins.running[MUSIC].version, "1.1.0");

    let deleted = Body::ChannelDeleted(v2::ChannelDeleted { channel_id: ROOM });
    let changes = send(&mut state, deleted).expect("the event applies");
    assert!(changes.contains(&Change::Activity(Row::Removed(1))));
    assert!(state.plugins.activities.is_empty());
}

/// A plugin may be turned off in a channel the member does not see, of which
/// nobody tells them.
#[test]
fn a_plugin_works_in_no_channel_the_member_lost_sight_of() {
    let works_in = |id: &str, channels: &[u64]| Plugin {
        channel_ids: channels.to_vec(),
        ..plugin(id, "1.0.0")
    };
    let other = "org.example.other";
    let plugins = vec![works_in(MUSIC, &[ROOM, 51]), works_in(other, &[51])];
    let mut state = session(plugins, vec![]);
    let deleted = |channel_id| Body::ChannelDeleted(v2::ChannelDeleted { channel_id });
    let changes = send(&mut state, deleted(ROOM));
    let gone = Change::Channel(Row::Removed(ROOM));
    assert_eq!(changes, Ok(vec![gone, Change::Plugins]));
    assert_eq!(state.plugins.running[MUSIC].channel_ids, [51]);
    assert_eq!(state.plugins.running[other].channel_ids, [51]);

    let created = Body::ChannelCreated(v2::ChannelCreated {
        channel: Some(v2::Channel {
            id: ROOM,
            ..v2::Channel::default()
        }),
    });
    send(&mut state, created).expect("the event applies");
    assert_eq!(state.plugins.running[MUSIC].channel_ids, [51]);
    // One where nothing works takes nothing of the plugins along.
    let changes = send(&mut state, deleted(ROOM));
    assert_eq!(changes, Ok(vec![Change::Channel(Row::Removed(ROOM))]));
}

#[test]
fn what_breaks_a_rule_is_not_there() {
    let long = "x".repeat(MAX_ACTIVITY_STATUS_CHARS + 1);
    let nameless = Activity {
        plugin_id: String::new(),
        ..activity(2, None)
    };
    let mut state = session(
        vec![plugin("", "1.0.0")],
        vec![activity(1, Some(&long)), nameless.clone()],
    );
    assert!(state.plugins.running.is_empty());
    let there: Vec<_> = state.plugins.activities.values().cloned().collect();
    assert_eq!(there, [Arc::new(activity(1, None))], "its line is none");
    assert_eq!(send(&mut state, runs(plugin("", "1.0.0"))), Ok(vec![]));
    assert_eq!(send(&mut state, starts(nameless)), Ok(vec![]));

    // The version of before does not run any more, whatever this one is.
    let good = send(&mut state, runs(plugin(MUSIC, "1.0.0")));
    assert_eq!(good, Ok(vec![Change::Plugins]));
    let faceless = Plugin {
        face: None,
        ..plugin(MUSIC, "1.1.0")
    };
    let broken = send(&mut state, runs(faceless.clone()));
    assert_eq!(broken, Ok(vec![Change::Plugins]));
    assert!(state.plugins.running.is_empty());
    assert_eq!(send(&mut state, runs(faceless)), Ok(vec![]));

    assert_eq!(
        send(&mut state, updates(1, Some(status(&long)))),
        Ok(vec![])
    );
}

#[test]
fn more_than_a_server_may_have_is_not_kept() {
    let ids = 1..=MAX_ACTIVITIES as u64 + 1;
    let named = |number: usize| plugin(&format!("org.example.p{number}"), "1.0.0");
    let mut state = session(
        (0..=MAX_PLUGINS).map(named).collect(),
        ids.map(|id| activity(id, None)).collect(),
    );
    assert_eq!(state.plugins.running.len(), MAX_PLUGINS);
    assert_eq!(state.plugins.activities.len(), MAX_ACTIVITIES);

    let known = named(0).id;
    assert_eq!(
        send(&mut state, runs(plugin(&known, "2.0.0"))),
        Ok(vec![Change::Plugins]),
        "one that is there may change"
    );
    let another = send(&mut state, runs(plugin(MUSIC, "1.0.0")));
    assert_eq!(another, Err(EventFault::TableFull));
    let line = send(&mut state, updates(1, Some(status("a song"))));
    assert_eq!(line, Ok(vec![upserted(activity(1, Some("a song")))]));
    let another = send(&mut state, starts(activity(1000, None)));
    assert_eq!(another, Err(EventFault::TableFull));
}
