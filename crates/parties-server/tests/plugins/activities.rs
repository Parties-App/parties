//! Who starts an activity, who ends it and who is told of it
//! (`docs/architecture/21-plugins.md` section 8), and how many there are.

use parties_perm::{ChannelId, Permissions};
use parties_plugin_host::Busy;
use parties_plugin_host::world::StartError;
use parties_proto::limits::{MAX_ACTIVITIES, MAX_ACTIVITIES_STARTED};
use parties_proto::v2::{self, ChannelKind, StatusCode, client_frame::Body, event};
use parties_testkit::TestPlugin;

use super::common::playing::{NOTHING, end, line, player, start};
use super::common::plugins::runs_and_hears;
use super::common::{Client, Harness, Login};
use super::{MUSIC, channels};

const BOTH: &str = "\"voice\", \"text\"";

fn sounding(id: &str) -> TestPlugin {
    player(id, "1.0.0", BOTH, 1).asking("voice-play = true")
}

struct Stage {
    h: Harness,
    owner: Client,
    bob: Client,
    room: ChannelId,
    text: ChannelId,
}

/// A plugin is on in a voice and a text channel, and Bob is a member.
fn stage(plugin: &TestPlugin) -> Stage {
    let (mut h, owner) = Harness::open();
    let room = h.create_channel(owner, ChannelKind::Voice, "room", None);
    let text = h.create_channel(owner, ChannelKind::Text, "words", None);
    let bob = h.join(2, "Bob");
    h.play(owner, plugin, &[room, text]);
    Stage {
        h,
        owner,
        bob,
        room,
        text,
    }
}

fn quiet() -> Stage {
    stage(&player(MUSIC, "1.0.0", BOTH, 1))
}

impl Stage {
    fn deny(&mut self, channel: ChannelId, denied: Permissions) {
        let everyone = self.h.everyone();
        self.h
            .overwrite_role(self.owner, channel, everyone, Permissions::EMPTY, denied);
    }

    /// The plugin asks for an activity for Bob.
    fn plugin_starts(&mut self, channel: ChannelId) -> Result<u64, StartError> {
        let (run, by) = (self.h.plugin_run(MUSIC), self.bob.user.0);
        let started = self
            .h
            .plugin_asks(MUSIC, run, |world| world.start_activity(channel.0, by));
        started.expect("it is wanted")
    }

    /// Bob may not start it, neither by himself nor through the plugin.
    fn refuses(&mut self, channel: ChannelId, code: StatusCode, missing: Permissions) {
        let (h, bob) = (&mut self.h, self.bob);
        let status = h.refused_whole(bob, start(MUSIC, channel), code);
        assert_eq!(status.missing_permissions, missing.bits());
        assert_eq!(self.plugin_starts(channel), Err(StartError::NotAllowed));
        self.h.check();
    }

    fn mute(&mut self, muted: bool) {
        let user_id = self.bob.user.0;
        let mute = Body::ServerMute(v2::ServerMute { user_id, muted });
        self.h.ok(self.owner, mute);
    }
}

fn kinds(h: &Harness, client: Client, mark: usize) -> Vec<&'static str> {
    let mut kinds = h.mirror(client).kinds_since(mark);
    kinds.retain(|kind| kind.starts_with("Activity"));
    kinds
}

/// Who ended the last activity that is over, as this client heard it.
fn who_ended(h: &Harness, client: Client) -> u64 {
    let mut events = h.mirror(client).events.iter().rev();
    let ended = events.find_map(|event| match &event.body {
        Some(event::Body::ActivityEnded(ended)) => Some(ended.ended_by),
        _ => None,
    });
    ended.expect("one is over")
}

#[test]
fn a_start_needs_the_right_and_in_a_voice_channel_the_way_in() {
    let mut s = quiet();
    let (room, text) = (s.room, s.text);
    for channel in [room, text] {
        s.deny(channel, Permissions::USE_ACTIVITIES);
        s.refuses(
            channel,
            StatusCode::PermissionDenied,
            Permissions::USE_ACTIVITIES,
        );
        s.deny(channel, Permissions::CONNECT);
    }
    s.refuses(room, StatusCode::PermissionDenied, Permissions::CONNECT);
    let written = s.h.start(s.bob, MUSIC, text);
    s.deny(room, Permissions::EMPTY);
    let played = s.plugin_starts(room).expect("nobody has to be there");

    let playing = s.h.playing(MUSIC).expect("it runs");
    let told: Vec<_> = playing.told().activities.clone().into_iter().collect();
    assert_eq!(told, [(written, false), (played, false)]);
    let started = |id| s.h.mirror(s.owner).activities[&id].clone();
    assert_eq!(
        started(written),
        v2::Activity {
            id: written,
            plugin_id: MUSIC.to_owned(),
            channel_id: text.0,
            started_by: s.bob.user.0,
            status: None,
        }
    );
    assert_eq!(started(played).started_by, s.bob.user.0);
    s.h.check();
}

#[test]
fn sound_is_brought_only_into_the_room_one_is_in_and_by_nobody_who_is_muted() {
    let mut s = stage(&sounding(MUSIC));
    let (room, text) = (s.room, s.text);
    s.refuses(room, StatusCode::FailedPrecondition, Permissions::EMPTY);
    let elsewhere = s.h.join(2, "Bob's phone");
    s.h.join_voice(elsewhere, room);
    s.deny(room, Permissions::USE_AUX_AUDIO);
    s.refuses(
        room,
        StatusCode::PermissionDenied,
        Permissions::USE_AUX_AUDIO,
    );
    s.deny(room, Permissions::EMPTY);
    s.mute(true);
    s.refuses(room, StatusCode::PermissionDenied, Permissions::EMPTY);
    // Nobody hears anything in a text channel.
    s.deny(text, Permissions::USE_AUX_AUDIO);
    let written = s.h.start(s.bob, MUSIC, text);
    s.mute(false);
    let played = s.h.start(s.bob, MUSIC, room);
    assert!(s.h.mirror(s.owner).activities.contains_key(&written));
    assert!(s.h.mirror(s.owner).activities.contains_key(&played));
    s.h.check();
}

#[test]
fn an_activity_begins_only_where_its_plugin_is_and_of_the_kind_it_says() {
    let mut s = stage(&player(MUSIC, "1.0.0", "\"voice\"", 1));
    let general = s.h.channel("general");
    let nowhere = Err(StartError::NoSuchChannel);
    for (channel, code) in [
        (general, StatusCode::NotFound),
        (ChannelId(999), StatusCode::NotFound),
        (s.text, StatusCode::Invalid),
    ] {
        s.h.refused_whole(s.bob, start(MUSIC, channel), code);
        assert_eq!(s.plugin_starts(channel), nowhere);
    }
    for (plugin, code) in [
        ("org.example.other", StatusCode::NotFound),
        ("no id", StatusCode::NotFound),
        ("", StatusCode::Invalid),
    ] {
        s.h.refused_whole(s.bob, start(plugin, s.room), code);
    }
    // A plugin that is wanted and does not run yet.
    let run = s.h.plugin_run(MUSIC);
    let state = super::common::playing::failed(Some(s.h.now));
    s.h.plugin_became(MUSIC, run, state);
    s.h.refused_whole(s.bob, start(MUSIC, s.room), StatusCode::NotFound);
    // The rights of somebody who is no member count for nothing.
    s.h.plays(MUSIC);
    let room = s.room.0;
    let started =
        s.h.plugin_asks(MUSIC, run, |world| world.start_activity(room, 4242));
    assert_eq!(started, Some(Err(StartError::NotAllowed)));
    s.h.check();
}

#[test]
fn an_activity_is_ended_by_who_started_it_and_by_who_leads_the_channel() {
    // Who may, on top of what everybody has, and with a plugin that has sound.
    let (lead, mutes) = (Permissions::MANAGE_CHANNELS, Permissions::MUTE_MEMBERS);
    for (held, sound, may) in [
        (Permissions::EMPTY, true, false),
        (lead, false, true),
        (mutes, false, false),
        (mutes, true, true),
    ] {
        let plugin = player(MUSIC, "1.0.0", BOTH, 1);
        let plugin = if sound { sounding(MUSIC) } else { plugin };
        let mut s = stage(&plugin);
        let started = s.h.start(s.bob, MUSIC, s.text);
        let other = s.h.join(3, "Other");
        let role = s.h.create_role(s.owner, "Role", held);
        s.h.assign(s.owner, other, role);
        if may {
            s.h.ok(other, end(started));
        } else {
            let denied = StatusCode::PermissionDenied;
            let status = s.h.refused_whole(other, end(started), denied);
            assert_eq!(status.missing_permissions, lead.bits());
            // One's own needs no right but to see the channel.
            s.deny(s.text, Permissions::USE_ACTIVITIES);
            s.h.ok(s.bob, end(started));
        }
        let playing = s.h.playing(MUSIC).expect("it runs");
        assert!(playing.told().activities.is_empty(), "the plugin is told");
        let by = if may { other } else { s.bob };
        assert_eq!(who_ended(&s.h, s.owner), by.user.0);
        s.h.refused_whole(s.bob, end(started), StatusCode::NotFound);
        assert_eq!(
            kinds(&s.h, s.owner, 0),
            ["ActivityStarted", "ActivityEnded"]
        );
        s.h.check();
    }
}

#[test]
fn whoever_loses_the_channel_loses_its_activities_and_has_them_again_with_it() {
    let mut s = quiet();
    let started = s.h.start(s.bob, MUSIC, s.text);
    let mark = s.h.mark(s.bob);
    s.deny(s.text, Permissions::VIEW_CHANNEL);
    assert!(s.h.mirror(s.bob).activities.is_empty());
    s.h.refused_whole(s.bob, end(started), StatusCode::NotFound);
    s.h.ask_music(|world| world.set_status(started, Some(line("a song"))));
    assert!(
        kinds(&s.h, s.bob, mark).is_empty(),
        "he hears nothing of it"
    );
    s.h.check();
    s.deny(s.text, Permissions::EMPTY);
    assert_eq!(kinds(&s.h, s.bob, mark), ["ActivityStarted"]);
    let seen = s.h.mirror(s.bob).activities[&started].status.clone();
    assert!(seen.is_some(), "with the line it has now");
    // A role does the same as an overwrite.
    let mark = s.h.mark(s.bob);
    let everyone = s.h.everyone();
    let base_revision = s.h.durable().roles[&everyone].revision;
    let held = s.h.durable().roles[&everyone].role.permissions;
    s.h.ok(
        s.owner,
        Body::UpdateRole(v2::UpdateRole {
            role_id: everyone.0,
            base_revision,
            permissions: Some((held - Permissions::VIEW_CHANNEL).bits()),
            ..Default::default()
        }),
    );
    s.h.ok(s.owner, end(started));
    assert!(kinds(&s.h, s.bob, mark).is_empty());
    s.h.check();
}

#[test]
fn the_line_of_an_activity_is_its_plugins_and_told_when_it_changes() {
    let mut s = quiet();
    let started = s.h.start(s.bob, MUSIC, s.text);
    let mark = s.h.mark(s.owner);
    let status = v2::ActivityStatus {
        progress: Some(v2::PluginTimed {
            start_ms: 1,
            end_ms: 2,
            paused_at_ms: None,
        }),
        ..line("a song")
    };
    s.h.ask_music(|world| world.set_status(started, Some(status.clone())));
    s.h.ask_music(|world| world.set_status(started, Some(status.clone())));
    s.h.ask_music(|world| world.set_status(999, Some(status.clone())));
    let events = &s.h.mirror(s.owner).events[mark..];
    let [event] = events else {
        panic!("once: {events:?}");
    };
    let Some(event::Body::ActivityUpdated(updated)) = &event.body else {
        panic!("{event:?}");
    };
    assert_eq!(updated.status, Some(status));
    s.h.join(4, "Late");
    s.h.ask_music(|world| world.set_status(started, None));
    assert_eq!(s.h.mirror(s.owner).activities[&started].status, None);
    s.h.check();
}

/// What another plugin runs is none of this one's business.
#[test]
fn a_plugin_ends_and_changes_only_what_is_its_own() {
    let mut s = quiet();
    let other = "org.example.other";
    s.h.play(s.owner, &player(other, "1.0.0", BOTH, 1), &[s.text]);
    let theirs = s.h.start(s.bob, other, s.text);
    let own = s.h.start(s.bob, MUSIC, s.text);
    s.h.ask_music(|world| world.set_status(theirs, Some(line("mine"))));
    s.h.ask_music(|world| world.end_activity(theirs));
    s.h.ask_music(|world| world.end_activity(own));
    assert_eq!(who_ended(&s.h, s.owner), 0, "its plugin did");
    let left = &s.h.mirror(s.owner).activities;
    assert_eq!(left.keys().copied().collect::<Vec<_>>(), [theirs]);
    assert_eq!(left[&theirs].status, None);
    s.h.check();
}

#[test]
fn one_member_starts_four_and_a_server_has_sixty_four() {
    let mut s = stage(&player(MUSIC, "1.0.0", BOTH, 4));
    // Another plugin counts as well.
    let other = "org.example.other";
    let (full, too_many) = (StatusCode::LimitExceeded, Err(StartError::TooMany));
    s.h.play(s.owner, &player(other, "1.0.0", BOTH, 1), &[s.room]);
    s.h.start(s.bob, other, s.room);
    for _ in 1..MAX_ACTIVITIES_STARTED {
        s.h.start(s.bob, MUSIC, s.text);
    }
    s.h.refused_whole(s.bob, start(MUSIC, s.room), full);
    assert_eq!(s.plugin_starts(s.room), too_many);

    // The channel is full before the server is.
    s.h.start(s.owner, MUSIC, s.text);
    s.h.refused_whole(s.owner, start(MUSIC, s.text), StatusCode::Conflict);
    let run = s.h.plugin_run(MUSIC);
    let (text, owner) = (s.text.0, s.owner.user.0);
    let running =
        s.h.plugin_asks(MUSIC, run, |world| world.start_activity(text, owner));
    assert_eq!(running, Some(Err(StartError::Running)));

    let more: Vec<ChannelId> = (0..15)
        .map(|n| {
            s.h.create_channel(s.owner, ChannelKind::Text, &format!("more {n}"), None)
        })
        .collect();
    let on: Vec<ChannelId> = more.iter().copied().chain([s.room, s.text]).collect();
    s.h.ok(s.owner, channels(&on));
    let mut last = None;
    for (n, channel) in more.iter().enumerate() {
        let seed = u8::try_from(10 + n).expect("a few");
        let member = s.h.join(seed, &format!("Member {n}"));
        for _ in 0..MAX_ACTIVITIES_STARTED {
            if s.h.durable().activities.len() < MAX_ACTIVITIES {
                last = Some(s.h.start(member, MUSIC, *channel));
            }
        }
    }
    assert_eq!(s.h.durable().activities.len(), MAX_ACTIVITIES);
    s.h.refused_whole(s.owner, start(MUSIC, s.room), full);
    s.h.ok(s.owner, end(last.expect("some")));
    s.h.start(s.owner, MUSIC, s.room);
    s.h.check();
}

/// Else it would tell of a channel they do not see, and they could end nothing
/// to have a place again.
#[test]
fn what_a_member_started_in_a_channel_they_no_longer_see_does_not_count() {
    let mut s = stage(&player(MUSIC, "1.0.0", BOTH, 4));
    let full = StatusCode::LimitExceeded;
    let hidden = s.h.start(s.bob, MUSIC, s.text);
    for _ in 1..MAX_ACTIVITIES_STARTED {
        s.h.start(s.bob, MUSIC, s.room);
    }
    let more = s.h.create_channel(s.owner, ChannelKind::Text, "more", None);
    s.h.ok(s.owner, channels(&[s.room, s.text, more]));
    s.h.refused_whole(s.bob, start(MUSIC, more), full);
    s.deny(s.text, Permissions::VIEW_CHANNEL);
    s.h.start(s.bob, MUSIC, more);
    s.h.refused_whole(s.bob, start(MUSIC, more), full);
    // It is there again with the channel, and he has one too many.
    s.deny(s.text, Permissions::EMPTY);
    s.h.refused_whole(s.bob, start(MUSIC, more), full);
    s.h.ok(s.bob, end(hidden));
    s.h.refused_whole(s.bob, start(MUSIC, more), full);
    s.h.check();
}

/// A plugin that is behind is told of no other activity, and then there is
/// none.
#[test]
fn an_activity_the_plugin_cannot_be_told_of_does_not_begin() {
    let mut s = quiet();
    let run = s.h.plugin_run(MUSIC);
    s.h.plugin_became(MUSIC, run, runs_and_hears(NOTHING, |_| Err(Busy)));
    let mark = s.h.mark(s.owner);
    s.h.refused_whole(s.bob, start(MUSIC, s.text), StatusCode::LimitExceeded);
    assert_eq!(s.plugin_starts(s.text), Err(StartError::TooMany));
    assert!(kinds(&s.h, s.owner, mark).is_empty());
    s.h.check();
}

/// A client of before has none of it, and nothing that would confuse it.
#[test]
fn a_client_without_the_feature_is_told_nothing_of_activities() {
    let mut s = quiet();
    let old = Login {
        without_features: true,
        ..Login::named("Old")
    };
    let session = s.h.login(5, &old).expect("admitted");
    let mark = s.h.mark(session);
    let started = s.h.start(s.bob, MUSIC, s.text);
    s.h.ask_music(|world| world.set_status(started, Some(line("a song"))));
    s.deny(s.text, Permissions::VIEW_CHANNEL);
    s.deny(s.text, Permissions::EMPTY);
    s.h.ok(s.bob, end(started));
    assert!(kinds(&s.h, session, mark).is_empty());
    s.h.start(s.bob, MUSIC, s.text);
    let late = s.h.login(5, &old).expect("admitted");
    assert!(s.h.mirror(late).activities.is_empty());
    assert!(kinds(&s.h, session, mark).is_empty());
}
