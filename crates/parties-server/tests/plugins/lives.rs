//! How long an activity lives: what it outlasts, and what ends it
//! (`docs/architecture/21-plugins.md` section 4.1).

use std::collections::BTreeMap;

use parties_perm::{ChannelId, Permissions};
use parties_proto::v2::{self, ChannelKind, StatusCode, client_frame::Body};
use parties_server::bounds::{ACTIVITY_ALONE_MS, ACTIVITY_END_AGAIN_MS};
use parties_testkit::TestPlugin;

use super::common::playing::{end, failed, line, player, start};
use super::common::temp::TempDatabase;
use super::common::{Client, Harness, OWNER_SEED, config};
use super::{MUSIC, channels, enable, remove};

const BOTH: &str = "\"voice\", \"text\"";

fn plays(version: &str) -> TestPlugin {
    player(MUSIC, version, BOTH, 1)
}

struct Stage {
    h: Harness,
    owner: Client,
    room: ChannelId,
    text: ChannelId,
    /// The activity in the voice channel, where the owner is, and that in the
    /// text channel.
    played: u64,
    written: u64,
}

fn over(mut h: Harness, owner: Client) -> Stage {
    let room = h.create_channel(owner, ChannelKind::Voice, "room", None);
    let text = h.create_channel(owner, ChannelKind::Text, "words", None);
    h.play(owner, &plays("1.0.0"), &[room, text]);
    h.join_voice(owner, room);
    let played = h.start(owner, MUSIC, room);
    let written = h.start(owner, MUSIC, text);
    h.ask_music(|world| world.set_status(played, Some(line("a song"))));
    Stage {
        h,
        owner,
        room,
        text,
        played,
        written,
    }
}

fn stage() -> Stage {
    let (h, owner) = Harness::open();
    over(h, owner)
}

impl Stage {
    /// The activities the clients, the world and, when it runs, the plugin
    /// have. That all of them have the same is checked on the way.
    fn there(&self) -> Vec<u64> {
        self.h.check();
        let activities = self.h.mirror(self.owner).activities.keys();
        activities.copied().collect()
    }

    fn both(&self) -> Vec<u64> {
        vec![self.played, self.written]
    }

    /// What the plugin was told of, each with whether it was there before.
    fn told(&self) -> BTreeMap<u64, bool> {
        let playing = self.h.playing(MUSIC).expect("it runs");
        let told = playing.told();
        told.activities.clone()
    }

    fn resumed(&self) -> BTreeMap<u64, bool> {
        self.both().into_iter().map(|id| (id, true)).collect()
    }
}

#[test]
fn it_outlasts_a_stop_of_the_server_and_comes_back_without_its_line() {
    let mut s = stage();
    s.h = s.h.restart();
    s.owner = s.h.join(OWNER_SEED, "Owner");
    assert_eq!(s.there(), s.both());
    let line = |s: &Stage| s.h.mirror(s.owner).activities[&s.played].status.clone();
    assert_eq!(line(&s), None, "the plugin that knew it has ended");
    s.h.plays(MUSIC);
    assert_eq!(s.told(), s.resumed());
    assert_eq!(s.there(), s.both());
}

#[test]
fn it_outlasts_a_fault_and_an_update_and_keeps_its_line() {
    let mut s = stage();
    let run = s.h.plugin_run(MUSIC);
    let again = parties_perm::Timestamp(s.h.now.0 + 1000);
    s.h.plugin_became(MUSIC, run, failed(Some(again)));
    assert_eq!(s.there(), s.both());
    s.h.plays(MUSIC);
    assert_eq!(s.told(), s.resumed());

    s.h.install(s.owner, &plays("1.1.0"));
    assert_eq!(s.there(), s.both(), "while it is prepared as well");
    assert_ne!(s.h.plugin_run(MUSIC), run);
    s.h.plays(MUSIC);
    assert_eq!(s.told(), s.resumed());
    assert_eq!(s.there(), s.both());
    let line = &s.h.mirror(s.owner).activities[&s.played].status;
    assert!(line.is_some(), "until the plugin says something else");
}

/// They are in the database and may come back, and nobody is told of them.
#[test]
fn a_server_without_plugins_says_nothing_of_the_activities_of_before() {
    let mut s = stage();
    s.h.plugins.offered = false;
    s.h = s.h.restart();
    s.owner = s.h.join(OWNER_SEED, "Owner");
    let bob = s.h.join(2, "Bob");
    let everyone = s.h.everyone();
    let nothing = Permissions::EMPTY;
    for denied in [Permissions::VIEW_CHANNEL, nothing] {
        s.h.overwrite_role(s.owner, s.text, everyone, nothing, denied);
    }
    let sees = |s: &Stage| s.h.mirror(bob).channels.contains_key(&s.text.0);
    assert!(sees(&s), "he has it again");
    assert_eq!(s.h.durable().activities.len(), 2);
    let channel_id = s.room.0;
    let deleted = Body::DeleteChannel(v2::DeleteChannel { channel_id });
    s.h.ok(s.owner, deleted);
    assert_eq!(
        s.h.durable().activities.len(),
        1,
        "it goes with its channel"
    );
    for client in [s.owner, bob] {
        let told = s.h.mirror(client).kinds_since(0);
        let told = told.iter().filter(|kind| kind.starts_with("Activity"));
        assert_eq!(told.count(), 0);
    }

    s.h.plugins.offered = true;
    s.h = s.h.restart();
    s.owner = s.h.join(OWNER_SEED, "Owner");
    assert_eq!(s.there(), [s.written]);
}

/// The number of an activity is given out like every other, also to a server
/// whose newest number it is.
#[test]
fn the_number_of_an_activity_is_nobodys_after_a_restart() {
    let s = stage();
    let newest = s.h.world.storage().max_assigned_id().expect("ids");
    assert_eq!(newest, s.written, "nothing came behind it");
    // The clock of the host went back meanwhile.
    let mut h = s.h.restart_at(parties_perm::Timestamp(1));
    let largest = h.world.storage().max_assigned_id().expect("ids");
    assert_eq!(largest, s.written);
    let ada = h.join(2, "Ada");
    assert!(ada.user.0 > s.written);
}

#[test]
fn it_ends_with_what_only_somebody_can_put_right() {
    type End = (&'static str, fn(&mut Stage));
    let ends: [End; 5] = [
        ("off", |s| drop(s.h.ok(s.owner, enable(false)))),
        ("removed", |s| drop(s.h.ok(s.owner, remove(false)))),
        ("on nowhere", |s| drop(s.h.ok(s.owner, channels(&[])))),
        ("failed for good", |s| {
            let run = s.h.plugin_run(MUSIC);
            s.h.plugin_became(MUSIC, run, failed(None));
        }),
        ("asks for more", |s| {
            let newer = plays("1.1.0").asking("chat-post = true");
            s.h.install(s.owner, &newer);
        }),
    ];
    for (what, end) in ends {
        let mut s = stage();
        let mark = s.h.mark(s.owner);
        end(&mut s);
        assert!(s.there().is_empty(), "{what}");
        let mut kinds = s.h.mirror(s.owner).kinds_since(mark);
        kinds.retain(|kind| !kind.starts_with("Plugin"));
        assert_eq!(kinds, ["ActivityEnded", "ActivityEnded"], "{what}");
        let h = s.h.restart();
        assert!(h.durable().activities.is_empty(), "{what}");
    }
}

/// The packages of a server that starts are read after the world is there.
#[test]
fn one_whose_package_is_gone_at_the_start_is_over_once_that_is_known() {
    let mut s = stage();
    let id = s.h.durable().plugins.keys().next().expect("it").clone();
    s.h.plugins.unreadable.insert(id);
    s.h = s.h.restart();
    s.owner = s.h.join(OWNER_SEED, "Owner");
    assert!(s.there().is_empty());

    // A host that turned plugins off for a while finds them as they were.
    let mut s = stage();
    s.h.plugins.offered = false;
    s.h = s.h.restart();
    s.owner = s.h.join(OWNER_SEED, "Owner");
    assert!(s.h.mirror(s.owner).activities.is_empty());
    s.h.check();
    s.h.plugins.offered = true;
    s.h = s.h.restart();
    s.owner = s.h.join(OWNER_SEED, "Owner");
    assert_eq!(s.there(), s.both());
}

#[test]
fn it_ends_where_its_plugin_is_no_more_and_nowhere_else() {
    let mut s = stage();
    s.h.ok(s.owner, channels(&[s.room]));
    assert_eq!(s.there(), [s.played]);

    let mut s = stage();
    s.h.install(s.owner, &player(MUSIC, "1.1.0", "\"text\"", 1));
    assert_eq!(s.there(), [s.written], "not for a voice channel any more");

    let mut s = stage();
    let mark = s.h.mark(s.owner);
    let gone = Body::DeleteChannel(v2::DeleteChannel {
        channel_id: s.text.0,
    });
    s.h.ok(s.owner, gone);
    assert_eq!(s.there(), [s.played]);
    assert_eq!(s.told().len(), 1, "the plugin is told");
    let kinds = s.h.mirror(s.owner).kinds_since(mark);
    let at = |kind| kinds.iter().position(|one| *one == kind);
    assert!(at("ActivityEnded").is_some());
    assert!(at("ActivityEnded") < at("ChannelDeleted"), "in this order");
}

#[test]
fn who_started_it_may_go_and_it_stays() {
    let mut s = stage();
    let bob = s.h.join(2, "Bob");
    let other =
        s.h.create_channel(s.owner, ChannelKind::Text, "other", None);
    s.h.ok(s.owner, channels(&[s.room, s.text, other]));
    let started = s.h.start(bob, MUSIC, other);
    s.h.ok(bob, Body::LeaveServer(v2::LeaveServer {}));
    assert_eq!(s.there(), [s.played, s.written, started]);
    s.h.plays(MUSIC);
    s.h = s.h.restart();
    assert_eq!(s.h.durable().activities.len(), 3);
}

/// The half an hour begins when the last one leaves, and anew each time.
#[test]
fn it_ends_half_an_hour_after_the_last_one_left_the_room() {
    let mut s = stage();
    let bob = s.h.join(2, "Bob");
    let leave = Body::LeaveVoice(v2::LeaveVoice {});
    s.h.advance(ACTIVITY_ALONE_MS * 3);
    assert_eq!(s.there(), [s.played], "the owner is there all the time");
    s.h.join_voice(bob, s.room);
    s.h.ok(s.owner, leave.clone());
    s.h.advance(ACTIVITY_ALONE_MS * 3);
    assert_eq!(s.there(), [s.played], "and then Bob");
    s.h.ok(bob, leave.clone());
    s.h.advance(ACTIVITY_ALONE_MS - 1);
    assert_eq!(s.there(), [s.played]);
    s.h.join_voice(bob, s.room);
    s.h.ok(bob, leave);
    let due = s.h.now.0 + ACTIVITY_ALONE_MS;
    assert_eq!(
        s.h.world.next_deadline(),
        Some(parties_perm::Timestamp(due))
    );
    s.h.advance(ACTIVITY_ALONE_MS - 1);
    assert_eq!(s.there(), [s.played], "the time begins anew");
    s.h.advance(1);
    assert!(s.there().is_empty());
    assert!(s.told().is_empty());
}

/// Nobody can be in a text channel, and nobody is in any room after a start:
/// both have the whole half an hour.
#[test]
fn nobody_there_counts_from_its_start_and_from_that_of_the_server() {
    let mut s = stage();
    s.h.advance(ACTIVITY_ALONE_MS - 1);
    assert_eq!(s.there(), s.both());
    s.h = s.h.restart();
    s.owner = s.h.join(OWNER_SEED, "Owner");
    s.h.advance(ACTIVITY_ALONE_MS - 1);
    assert_eq!(s.there(), s.both());
    s.h.advance(1);
    assert!(s.there().is_empty());
}

/// The plugin that comes back is told of its own.
#[test]
fn a_run_goes_on_with_nothing_of_another_plugin() {
    let mut s = stage();
    let other = "org.example.other";
    s.h.play(s.owner, &player(other, "1.0.0", BOTH, 1), &[s.room]);
    let theirs = s.h.start(s.owner, other, s.room);
    let run = s.h.plugin_run(MUSIC);
    let again = parties_perm::Timestamp(s.h.now.0 + 1000);
    s.h.plugin_became(MUSIC, run, failed(Some(again)));
    s.h.plays(MUSIC);
    assert_eq!(s.told(), s.resumed());
    assert_eq!(s.there(), [s.played, s.written, theirs]);
}

/// The plugin was told of it before it was written down.
#[test]
fn an_activity_the_database_refuses_is_over_for_its_plugin() {
    let file = TempDatabase::new("activity-starts");
    let mut h = Harness::over(file.open(), config());
    let owner = h.join(OWNER_SEED, "Owner");
    let mut s = over(h, owner);
    s.h.ok(s.owner, end(s.written));
    let refuse = "CREATE TRIGGER none BEFORE INSERT ON plugin_activities \
        BEGIN SELECT RAISE(ABORT, 'no'); END;";
    let other = rusqlite::Connection::open(&file.0).expect("the file");
    other.execute_batch(refuse).expect("the trigger");
    let frame = v2::ClientFrame {
        request_id: 1,
        reason: String::new(),
        body: Some(start(MUSIC, s.text)),
    };
    let handled = s.h.world.handle(s.owner.session, frame, s.h.now);
    let status = handled.response.and_then(|response| response.status);
    let internal = StatusCode::Internal as i32;
    assert_eq!(status.map(|status| status.code), Some(internal));
    assert!(handled.outcome.storage_error.is_some());
    assert!(handled.outcome.events.is_empty());
    assert_eq!(s.there(), [s.played]);
    assert_eq!(s.told(), [(s.played, false)].into());
}

/// An activity is over once the database says so, and not before.
#[test]
fn a_database_that_refuses_the_end_is_asked_again() {
    let file = TempDatabase::new("activity-ends");
    let mut h = Harness::over(file.open(), config());
    let owner = h.join(OWNER_SEED, "Owner");
    let mut s = over(h, owner);
    let refuse = "CREATE TRIGGER stay BEFORE DELETE ON plugin_activities \
        BEGIN SELECT RAISE(ABORT, 'no'); END;";
    let other = rusqlite::Connection::open(&file.0).expect("the file");
    other.execute_batch(refuse).expect("the trigger");
    s.h.now.0 += ACTIVITY_ALONE_MS;
    let outcome = s.h.world.tick(s.h.now);
    assert!(outcome.storage_error.is_some());
    assert!(outcome.events.is_empty());
    assert_eq!(s.there(), s.both());
    let again = parties_perm::Timestamp(s.h.now.0 + ACTIVITY_END_AGAIN_MS);
    assert_eq!(s.h.world.next_deadline(), Some(again));

    // What does not end it does not refuse another one either.
    let full = StatusCode::Conflict;
    s.h.now.0 += 1;
    let frame = v2::ClientFrame {
        request_id: 1,
        reason: String::new(),
        body: Some(start(MUSIC, s.text)),
    };
    let handled = s.h.world.handle(s.owner.session, frame, s.h.now);
    let status = handled.response.and_then(|response| response.status);
    assert_eq!(status.map(|status| status.code), Some(full as i32));

    other.execute_batch("DROP TRIGGER stay;").expect("dropped");
    s.h.now = again;
    let outcome = s.h.world.tick(s.h.now);
    s.h.absorb(outcome);
    assert_eq!(s.there(), [s.played]);
}
