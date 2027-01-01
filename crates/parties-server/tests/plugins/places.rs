//! Where the plugins that run are turned on: each member hears of the channels
//! they see, and of no other (`docs/architecture/21-plugins.md` section 6).

use parties_perm::{ChannelId, Permissions};
use parties_proto::v2::ChannelKind;

use super::common::playing::player;
use super::common::{Client, Harness, Login};
use super::{MUSIC, channels};

struct Stage {
    h: Harness,
    owner: Client,
    bob: Client,
    open: ChannelId,
    hidden: ChannelId,
}

impl Stage {
    /// A plugin runs, and Bob does not see one of two rooms.
    fn new() -> Self {
        let (mut h, owner) = Harness::open();
        let open = h.create_channel(owner, ChannelKind::Voice, "open", None);
        let hidden = h.create_channel(owner, ChannelKind::Voice, "hidden", None);
        let bob = h.join(2, "Bob");
        let mut stage = Self {
            h,
            owner,
            bob,
            open,
            hidden,
        };
        stage.hides(true);
        let plugin = player(MUSIC, "1.0.0", "\"voice\"", 1);
        stage.h.play(owner, &plugin, &[open]);
        stage
    }

    fn hides(&mut self, hides: bool) {
        let everyone = self.h.everyone();
        let none = Permissions::EMPTY;
        let denied = if hides {
            Permissions::VIEW_CHANNEL
        } else {
            none
        };
        self.h
            .overwrite_role(self.owner, self.hidden, everyone, none, denied);
    }

    fn turns_on(&mut self, rooms: &[ChannelId]) {
        self.h.ok(self.owner, channels(rooms));
        self.h.check();
    }

    fn seen(&self, by: Client) -> &[u64] {
        &self.h.mirror(by).plugins[MUSIC].channel_ids
    }

    /// How often this client was told about plugins since the mark.
    fn news(&self, by: Client, mark: usize) -> usize {
        let kinds = self.h.mirror(by).kinds_since(mark);
        kinds
            .iter()
            .filter(|kind| kind.starts_with("Plugin"))
            .count()
    }
}

#[test]
fn nobody_hears_of_a_channel_they_do_not_see() {
    let mut s = Stage::new();
    assert_eq!(s.seen(s.bob), [s.open.0]);
    let mark = s.h.mark(s.bob);
    s.turns_on(&[s.open, s.hidden]);
    assert_eq!(s.seen(s.owner), [s.open.0, s.hidden.0]);
    assert_eq!(s.seen(s.bob), [s.open.0]);
    // Not even that something changed.
    assert_eq!(s.news(s.bob, mark), 0);
    // Nor at a sign-in.
    let ada = s.h.login(3, &Login::named("Ada")).expect("a member");
    assert_eq!(s.seen(ada), [s.open.0]);
    s.h.check();
}

#[test]
fn whoever_comes_to_see_a_channel_hears_what_works_in_it() {
    let mut s = Stage::new();
    s.turns_on(&[s.open, s.hidden]);
    let mark = s.h.mark(s.bob);
    s.hides(false);
    assert_eq!(s.seen(s.bob), [s.open.0, s.hidden.0]);
    assert_eq!(s.news(s.bob, mark), 1);
    s.h.check();
    // One nothing works in is not worth a word.
    s.hides(true);
    s.turns_on(&[s.open]);
    let mark = s.h.mark(s.bob);
    s.hides(false);
    assert_eq!(s.news(s.bob, mark), 0);
    s.h.check();
}

/// A client of before would not know what to do with it.
#[test]
fn a_client_without_plugins_hears_nothing_when_it_comes_to_see_a_channel() {
    let mut s = Stage::new();
    s.turns_on(&[s.open, s.hidden]);
    let old = Login {
        without_features: true,
        ..Login::named("Old")
    };
    let old = s.h.login(3, &old).expect("admitted");
    let mark = s.h.mark(old);
    s.hides(false);
    let channels = &s.h.mirror(old).channels;
    assert!(channels.contains_key(&s.hidden.0), "it sees the channel");
    assert_eq!(s.news(old, mark), 0);
}

#[test]
fn a_plugin_is_turned_on_and_off_in_a_channel_while_it_runs() {
    let mut s = Stage::new();
    let mark = s.h.mark(s.bob);
    s.turns_on(&[]);
    assert!(s.seen(s.bob).is_empty());
    s.turns_on(&[s.open]);
    assert_eq!(s.seen(s.bob), [s.open.0]);
    assert_eq!(s.news(s.bob, mark), 2);
}

#[test]
fn a_plugin_says_whether_it_may_play_sound() {
    let (mut h, owner) = Harness::open();
    let quiet = player(MUSIC, "1.0.0", "\"voice\"", 1);
    h.play(owner, &quiet, &[]);
    assert!(!h.mirror(owner).plugins[MUSIC].plays_sound);
    let loud = player("org.example.loud", "1.0.0", "\"voice\"", 1);
    h.play(owner, &loud.asking("voice-play = true"), &[]);
    assert!(h.mirror(owner).plugins["org.example.loud"].plays_sound);
}
