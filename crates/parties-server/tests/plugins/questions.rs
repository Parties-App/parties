//! What a running plugin learns when it asks, and that it learns nothing of a
//! channel it is not on for.

use parties_perm::{ChannelId, Permissions};
use parties_plugin_api::manifest::PluginId;
use parties_plugin_host::world::{Right, RoleAnswer, Value};
use parties_proto::v2::{self, ChannelKind, client_frame::Body};
use parties_server::plugins::RunId;
use parties_server::world::AskingPlugin;
use parties_testkit::TestPlugin;

use super::common::{Client, Harness};
use super::{MUSIC, SETTINGS, approve, channels, enable, secret, set, text};

const RIGHTS: [Right; 3] = [Right::ManageActivity, Right::Write, Right::PlaySound];

fn ask<T>(h: &mut Harness, question: impl FnOnce(&mut AskingPlugin<'_>) -> T) -> T {
    let run = h.plugin_run(MUSIC);
    ask_as(h, run, question).expect("the plugin is wanted")
}

fn ask_as<T>(
    h: &mut Harness,
    run: RunId,
    question: impl FnOnce(&mut AskingPlugin<'_>) -> T,
) -> Option<T> {
    let plugin = PluginId::parse(MUSIC).expect("an id");
    let (answer, outcome) = h.world.plugin_asks(&plugin, run, h.now, question);
    h.absorb(outcome);
    answer
}

/// A server on which a plugin that asks for `asks` is on for these channels.
fn wanted(h: &mut Harness, owner: Client, asks: &str, on: &[ChannelId]) {
    let package = TestPlugin::new(MUSIC, "1.0.0").with_settings(SETTINGS);
    h.install(owner, &package.asking(&format!("{asks} = true")));
    h.ok(owner, approve("1.0.0", &[asks]));
    h.ok(owner, set(&[("token", secret("hush"))]));
    h.ok(owner, channels(on));
    h.ok(owner, enable(true));
}

#[test]
fn of_a_channel_it_is_not_on_for_it_learns_nothing() {
    let (mut h, owner) = Harness::open();
    let on = h.create_channel(owner, ChannelKind::Voice, "on", None);
    let off = h.create_channel(owner, ChannelKind::Voice, "off", None);
    let bob = h.join(2, "Bob");
    h.join_voice(owner, on);
    h.join_voice(bob, off);
    wanted(&mut h, owner, "voice-play", &[on]);

    let nowhere = ChannelId(4242);
    let table = [(on, true), (off, false), (nowhere, false)];
    for (channel, knows) in table {
        let named = ask(&mut h, |world| world.channels());
        assert_eq!(named.iter().any(|named| named.id == channel.0), knows);
        let there = ask(&mut h, |world| world.in_voice(channel.0));
        assert_eq!(!there.is_empty(), knows, "{channel:?}");
        for right in RIGHTS {
            // The owner may do everything everywhere.
            let may = ask(&mut h, |world| {
                world.allowed(owner.user.0, channel.0, right)
            });
            assert_eq!(may, knows, "{channel:?} {right:?}");
        }
    }
    let named = ask(&mut h, |world| world.channels());
    assert_eq!((&named[0].name[..], named[0].voice), ("on", true));
    let there = ask(&mut h, |world| world.in_voice(on.0));
    assert_eq!((there[0].id, &there[0].name[..]), (owner.user.0, "Owner"));

    // From one moment to the next.
    h.ok(owner, channels(&[off]));
    assert!(ask(&mut h, |world| world.in_voice(on.0)).is_empty());
    let there = ask(&mut h, |world| world.in_voice(off.0));
    assert_eq!(there[0].id, bob.user.0);
    h.ok(owner, channels(&[]));
    assert!(ask(&mut h, |world| world.channels()).is_empty());
}

#[test]
fn a_run_nobody_wants_any_more_gets_no_answer() {
    let (mut h, owner) = Harness::open();
    let general = h.channel("general");
    wanted(&mut h, owner, "voice-play", &[general]);
    let run = h.plugin_run(MUSIC);
    assert!(ask_as(&mut h, run, |world| world.setting("token")).is_some());
    h.ok(owner, enable(false));
    assert!(ask_as(&mut h, run, |world| world.setting("token")).is_none());
    h.ok(owner, enable(true));
    assert!(ask_as(&mut h, run, |world| world.setting("token")).is_none());
}

#[test]
fn members_are_told_by_the_name_they_are_shown_with_and_strangers_are_not() {
    let (mut h, owner) = Harness::open();
    wanted(&mut h, owner, "voice-play", &[]);
    let bob = h.join(2, "Bob");
    let ids = [bob.user.0, 4242, owner.user.0];
    let found = ask(&mut h, |world| world.members(&ids));
    let found: Vec<_> = found.iter().map(|m| (m.id, &m.name[..])).collect();
    assert_eq!(found, [(bob.user.0, "Bob"), (owner.user.0, "Owner")]);
}

/// What the permission engine says for the member, and nothing else.
#[test]
fn a_right_is_what_the_member_has_in_that_channel() {
    let (mut h, owner) = Harness::open();
    let room = h.create_channel(owner, ChannelKind::Voice, "room", None);
    let bob = h.join(2, "Bob");
    wanted(&mut h, owner, "voice-play", &[room]);
    let role = h.create_role(owner, "Role", Permissions::EMPTY);
    h.assign(owner, bob, role);
    let of_bob = |h: &mut Harness| {
        RIGHTS.map(|right| ask(h, |world| world.allowed(bob.user.0, room.0, right)))
    };
    let view = Permissions::VIEW_CHANNEL;
    // Everything an activity could need is off, but for what the row says.
    let watched = Permissions::MANAGE_CHANNELS
        | Permissions::MUTE_MEMBERS
        | Permissions::SEND_MESSAGES
        | Permissions::USE_AUX_AUDIO
        | view;
    for (held, may) in [
        (view, [false, false, false]),
        (view | Permissions::MANAGE_CHANNELS, [true, false, false]),
        (view | Permissions::MUTE_MEMBERS, [true, false, false]),
        (view | Permissions::SEND_MESSAGES, [false, true, false]),
        (view | Permissions::USE_AUX_AUDIO, [false, false, true]),
        (watched - view, [false, false, false]),
    ] {
        h.overwrite_role(owner, room, role, held, watched - held);
        assert_eq!(of_bob(&mut h), may, "{held:?}");
    }
    h.overwrite_role(owner, room, role, watched, Permissions::EMPTY);
    assert_eq!(of_bob(&mut h), [true, true, true]);
    h.join_voice(bob, room);
    h.ok(
        owner,
        Body::ServerMute(v2::ServerMute {
            user_id: bob.user.0,
            muted: true,
        }),
    );
    assert_eq!(of_bob(&mut h), [true, true, false], "a moderator muted him");
    for right in RIGHTS {
        assert!(!ask(&mut h, |world| world.allowed(4242, room.0, right)));
    }
}

/// Muting is about sound: it ends an activity only of a plugin that makes
/// some.
#[test]
fn who_mutes_members_manages_only_an_activity_with_sound() {
    for (asks, may) in [("voice-play", true), ("chat-post", false)] {
        let (mut h, owner) = Harness::open();
        let general = h.channel("general");
        let bob = h.join(2, "Bob");
        let role = h.create_role(owner, "Role", Permissions::MUTE_MEMBERS);
        h.assign(owner, bob, role);
        wanted(&mut h, owner, asks, &[general]);
        let answer = ask(&mut h, |world| {
            world.allowed(bob.user.0, general.0, Right::ManageActivity)
        });
        assert_eq!(answer, may, "{asks}");
    }
}

#[test]
fn a_setting_is_its_value_or_what_the_manifest_says_and_roles_are_only_asked_about() {
    let (mut h, owner) = Harness::open();
    wanted(&mut h, owner, "voice-play", &[]);
    let bob = h.join(2, "Bob");
    let role = h.create_role(owner, "Dj", Permissions::EMPTY);
    let get = |h: &mut Harness, key: &str| ask(h, |world| world.setting(key));
    let has = |h: &mut Harness, by: Client| ask(h, |world| world.has_role_of(by.user.0, "djs"));

    let hush = Some(Value::Text("hush".to_owned()));
    assert_eq!(get(&mut h, "token"), hush, "a secret reaches the plugin");
    assert_eq!(get(&mut h, "volume"), Some(Value::Number(5.0)));
    for unset in ["greeting", "look", "djs", "no-such-setting"] {
        assert_eq!(get(&mut h, unset), None, "{unset}");
    }
    assert_eq!(has(&mut h, bob), RoleAnswer::NotSet);

    h.ok(
        owner,
        set(&[
            ("greeting", text("hello")),
            ("volume", text("7")),
            ("loud", text("true")),
            ("look", text("dark")),
            ("djs", text(&role.0.to_string())),
        ]),
    );
    let hello = Value::Text("hello".to_owned());
    assert_eq!(get(&mut h, "greeting"), Some(hello));
    assert_eq!(get(&mut h, "volume"), Some(Value::Number(7.0)));
    assert_eq!(get(&mut h, "loud"), Some(Value::Toggle(true)));
    let dark = Value::Choice("dark".to_owned());
    assert_eq!(get(&mut h, "look"), Some(dark));
    assert_eq!(get(&mut h, "djs"), None);

    assert_eq!(has(&mut h, bob), RoleAnswer::No);
    h.assign(owner, bob, role);
    assert_eq!(has(&mut h, bob), RoleAnswer::Yes);
    let everyone = h.everyone().0.to_string();
    h.ok(owner, set(&[("djs", text(&everyone))]));
    assert_eq!(has(&mut h, owner), RoleAnswer::Yes);
}
