//! Who has a page of an activity, and what ends it
//! (`docs/architecture/21-plugins.md` section 6). What goes over it is in
//! `net_plugins/`.

use parties_perm::{ChannelId, Permissions};
use parties_plugin_host::Busy;
use parties_proto::v2::{self, ChannelKind, PageEndReason, client_frame::Body};
use parties_server::bounds::ACTIVITY_ALONE_MS;
use parties_server::plugins::News;
use parties_testkit::TestPlugin;

use super::common::playing::{HeldPage, NOTHING, end, failed, player, start};
use super::common::plugins::runs_and_hears;
use super::common::{Client, Harness, OWNER_SEED};
use super::{MUSIC, channels, enable, remove};

fn plays(version: &str) -> TestPlugin {
    player(MUSIC, version, "\"voice\", \"text\"", 2)
}

struct Stage {
    h: Harness,
    owner: Client,
    bob: Client,
    room: ChannelId,
    text: ChannelId,
    /// The activity in the voice channel, where nobody is, and that in the
    /// text channel.
    played: u64,
    written: u64,
}

fn stage() -> Stage {
    let (mut h, owner) = Harness::open();
    let room = h.create_channel(owner, ChannelKind::Voice, "room", None);
    let text = h.create_channel(owner, ChannelKind::Text, "words", None);
    let bob = h.join(2, "Bob");
    h.play(owner, &plays("1.0.0"), &[room, text]);
    let played = h.start(owner, MUSIC, room);
    let written = h.start(owner, MUSIC, text);
    Stage {
        h,
        owner,
        bob,
        room,
        text,
        played,
        written,
    }
}

impl Stage {
    fn deny(&mut self, channel: ChannelId, denied: Permissions) {
        let everyone = self.h.everyone();
        self.h
            .overwrite_role(self.owner, channel, everyone, Permissions::EMPTY, denied);
    }

    fn opens(&mut self, by: Client, activity: u64) -> HeldPage {
        let page = self.h.open_page(by, activity).expect("a page");
        self.h.check();
        page
    }

    fn refused(&mut self, by: Client, activity: u64) -> PageEndReason {
        let refused = self.h.open_page(by, activity);
        self.h.check();
        refused.expect_err("there is no page")
    }

    fn there(&self) -> Vec<u64> {
        self.h.check();
        let activities = self.h.mirror(self.owner).activities.keys();
        activities.copied().collect()
    }
}

/// What a member does not see is not there, whichever way it is gone.
#[test]
fn who_sees_no_channel_is_told_the_same_as_of_an_activity_that_is_over() {
    let mut s = stage();
    let over = s.h.start(s.owner, MUSIC, s.text);
    s.h.ok(s.owner, end(over));
    s.deny(s.text, Permissions::VIEW_CHANNEL);
    for activity in [s.written, over, 4242, 0] {
        assert_eq!(s.refused(s.bob, activity), PageEndReason::NotFound);
    }
    // Whoever sees it and may take no part is told that.
    s.deny(s.text, Permissions::USE_ACTIVITIES);
    assert_eq!(s.refused(s.bob, s.written), PageEndReason::NotAllowed);
    s.deny(s.text, Permissions::CONNECT);
    s.opens(s.bob, s.written);
    s.deny(s.room, Permissions::CONNECT);
    assert_eq!(s.refused(s.bob, s.played), PageEndReason::NotAllowed);
    s.opens(s.owner, s.played);
}

#[test]
fn whoever_loses_the_right_loses_the_page_and_the_owner_keeps_theirs() {
    use PageEndReason::{NotAllowed, Over};
    for (in_voice, denied, reason) in [
        (false, Permissions::VIEW_CHANNEL, Over),
        (false, Permissions::USE_ACTIVITIES, NotAllowed),
        (true, Permissions::VIEW_CHANNEL, Over),
        (true, Permissions::CONNECT, NotAllowed),
    ] {
        let mut s = stage();
        let (channel, activity, other) = if in_voice {
            (s.room, s.played, s.written)
        } else {
            (s.text, s.written, s.played)
        };
        let phone = s.h.join(2, "Bob's phone");
        let lost = [s.opens(s.bob, activity), s.opens(phone, activity)];
        let kept = [s.opens(s.owner, activity), s.opens(s.bob, other)];
        s.deny(channel, denied);
        s.h.check();
        assert!(lost.iter().all(|page| page.end() == Some(reason)));
        assert!(kept.iter().all(|page| page.end().is_none()));
    }
}

/// Not only what somebody sets for a channel takes the right away.
#[test]
fn who_is_in_a_timeout_or_banned_has_no_page() {
    let mut s = stage();
    let page = s.opens(s.bob, s.written);
    let timeout = v2::TimeoutMember {
        user_id: s.bob.user.0,
        duration_seconds: 60,
    };
    s.h.ok(s.owner, Body::TimeoutMember(timeout));
    s.h.check();
    assert_eq!(page.end(), Some(PageEndReason::NotAllowed));
    assert_eq!(s.refused(s.bob, s.written), PageEndReason::NotAllowed);
    s.h.advance(60_000);
    s.opens(s.bob, s.written);
    let ban = v2::BanMember {
        user_id: s.bob.user.0,
        ..v2::BanMember::default()
    };
    s.h.ok(s.owner, Body::BanMember(ban));
    s.h.check();
    assert!(s.h.open_pages().is_empty());
}

#[test]
fn a_page_ends_with_its_session_and_with_nobody_elses() {
    let mut s = stage();
    let phone = s.h.join(2, "Bob's phone");
    let pages = [
        s.opens(s.bob, s.written),
        s.opens(s.bob, s.played),
        s.opens(phone, s.written),
    ];
    s.h.disconnect(s.bob);
    s.h.check();
    assert_eq!(pages[2].end(), None);
    assert_eq!(s.h.open_pages().len(), 1);
    // Whoever served it says so as well, and nothing comes of it.
    s.h.close_page(&pages[0]);
    assert_eq!(s.h.open_pages().len(), 1);
    s.h.ok(phone, Body::LeaveServer(v2::LeaveServer {}));
    s.h.check();
    assert!(s.h.open_pages().is_empty());
}

#[test]
fn a_page_ends_with_its_run_and_with_what_nobody_wants_any_more() {
    use PageEndReason::{Over, Restarted};
    type End = (&'static str, fn(&mut Stage), PageEndReason);
    let ends: [End; 7] = [
        (
            "a fault",
            |s| {
                let run = s.h.plugin_run(MUSIC);
                let again = parties_perm::Timestamp(s.h.now.0 + 1000);
                s.h.plugin_became(MUSIC, run, failed(Some(again)));
            },
            Restarted,
        ),
        (
            "an update",
            |s| drop(s.h.install(s.owner, &plays("1.1.0"))),
            Restarted,
        ),
        (
            "a fault for good",
            |s| {
                let run = s.h.plugin_run(MUSIC);
                s.h.plugin_became(MUSIC, run, failed(None));
            },
            Restarted,
        ),
        ("off", |s| drop(s.h.ok(s.owner, enable(false))), Over),
        ("removed", |s| drop(s.h.ok(s.owner, remove(false))), Over),
        ("on nowhere", |s| drop(s.h.ok(s.owner, channels(&[]))), Over),
        (
            "without its channel",
            |s| {
                let channel_id = s.text.0;
                let gone = v2::DeleteChannel { channel_id };
                s.h.ok(s.owner, Body::DeleteChannel(gone));
            },
            Over,
        ),
    ];
    for (what, ends, reason) in ends {
        let mut s = stage();
        let page = s.opens(s.bob, s.written);
        ends(&mut s);
        s.h.check();
        assert_eq!(page.end(), Some(reason), "{what}");
    }
}

/// Between two runs there is nobody to open it.
#[test]
fn there_is_no_page_while_the_plugin_does_not_run() {
    let mut s = stage();
    let run = s.h.plugin_run(MUSIC);
    let again = parties_perm::Timestamp(s.h.now.0 + 1000);
    s.h.plugin_became(MUSIC, run, failed(Some(again)));
    assert_eq!(s.refused(s.bob, s.written), PageEndReason::NotRunning);
    let playing = s.h.plays(MUSIC);
    let page = s.opens(s.bob, s.written);
    let told: Vec<_> = playing.told().pages.clone().into_iter().collect();
    assert_eq!(told, [(page.view, s.written)]);
}

#[test]
fn a_plugin_that_cannot_be_told_of_a_page_has_none() {
    let mut s = stage();
    let run = s.h.plugin_run(MUSIC);
    let hears = |news| match news {
        News::Opened(..) => Err(Busy),
        _ => Ok(()),
    };
    s.h.plugin_became(MUSIC, run, runs_and_hears(NOTHING, hears));
    assert_eq!(s.refused(s.bob, s.written), PageEndReason::Busy);
    // It does not count as somebody who is there either.
    s.h.advance(ACTIVITY_ALONE_MS);
    assert!(s.there().is_empty());
}

/// The half an hour begins when the last page of an activity closes, and the
/// last one leaves the room.
#[test]
fn an_open_page_is_somebody_who_is_there() {
    let mut s = stage();
    s.h.join_voice(s.owner, s.room);
    let first = s.opens(s.bob, s.written);
    let second = s.opens(s.owner, s.written);
    s.h.advance(ACTIVITY_ALONE_MS * 3);
    assert_eq!(s.there(), [s.played, s.written]);
    s.h.close_page(&first);
    s.h.advance(ACTIVITY_ALONE_MS * 3);
    assert_eq!(s.there(), [s.played, s.written], "the other is open");
    s.h.close_page(&second);
    let due = parties_perm::Timestamp(s.h.now.0 + ACTIVITY_ALONE_MS);
    assert_eq!(s.h.world.next_deadline(), Some(due));
    s.h.advance(ACTIVITY_ALONE_MS - 1);
    assert_eq!(s.there(), [s.played, s.written]);
    s.h.advance(1);
    assert_eq!(s.there(), [s.played]);

    // In a voice channel a page counts beside the people.
    let watched = s.opens(s.bob, s.played);
    s.h.ok(s.owner, Body::LeaveVoice(v2::LeaveVoice {}));
    s.h.advance(ACTIVITY_ALONE_MS * 3);
    assert_eq!(s.there(), [s.played], "the page is open");
    s.h.join_voice(s.owner, s.room);
    s.h.close_page(&watched);
    s.h.advance(ACTIVITY_ALONE_MS * 3);
    assert_eq!(s.there(), [s.played], "the owner is there");
    s.h.ok(s.owner, Body::LeaveVoice(v2::LeaveVoice {}));
    s.h.advance(ACTIVITY_ALONE_MS);
    assert!(s.there().is_empty());
}

/// A page that ends by itself is nobody who is there, and one that is closed
/// begins no new half an hour when others were gone before.
#[test]
fn the_half_an_hour_begins_with_the_last_one_only() {
    let mut s = stage();
    let page = s.opens(s.bob, s.written);
    s.h.advance(ACTIVITY_ALONE_MS / 2);
    assert_eq!(page.end(), None);
    s.h.disconnect(s.bob);
    s.h.advance(ACTIVITY_ALONE_MS / 2);
    assert_eq!(s.there(), [s.written], "the other had half an hour");
    // The room was empty before, and whoever comes and goes elsewhere begins
    // nothing anew.
    s.h.join_voice(s.owner, s.room);
    s.h.ok(s.owner, Body::LeaveVoice(v2::LeaveVoice {}));
    s.h.advance(ACTIVITY_ALONE_MS / 2);
    assert!(s.there().is_empty());

    // After a restart nobody is there, and there are no pages.
    let mut s = stage();
    s.opens(s.bob, s.written);
    s.h = s.h.restart();
    s.owner = s.h.join(OWNER_SEED, "Owner");
    s.h.plays(MUSIC);
    s.h.advance(ACTIVITY_ALONE_MS);
    assert!(s.there().is_empty());
}

/// The plugin hears of a page before the answer to it is on its way, and of
/// its end before anything else becomes of the activity.
#[test]
fn a_page_is_of_the_run_that_knows_it() {
    let mut s = stage();
    let old = s.opens(s.bob, s.written);
    let playing = s.h.plays(MUSIC);
    assert_eq!(old.end(), Some(PageEndReason::Restarted));
    assert!(playing.told().pages.is_empty(), "it is told of no other's");
    let new = s.opens(s.bob, s.written);
    assert_ne!(new.view, old.view);
    // Whoever served the old one is late.
    s.h.close_page(&old);
    s.h.check();
    assert_eq!(new.end(), None);
    s.h.close_page(&new);
    assert!(playing.told().pages.is_empty());
    s.h.request(s.owner, start(MUSIC, s.text));
    s.h.check();
}
