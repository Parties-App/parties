//! The commands members give a plugin: who may, how many, and who gets the
//! answer (`docs/architecture/21-plugins.md` section 6).

use parties_perm::{ChannelId, Permissions};
use parties_plugin_host::Busy;
use parties_plugin_host::world::{Command, Member};
use parties_proto::limits::MAX_PLUGIN_COMMANDS_UNDER_WAY;
use parties_proto::v2::{
    self, ChannelKind, PluginCommandOutcome, StatusCode, client_frame::Body, plugin_text::Kind,
};

use super::common::playing::{NOTHING, Playing, command, failed, plain, player};
use super::common::plugins::runs_and_hears;
use super::common::{Client, Harness};
use super::{MUSIC, channels, enable, remove};

struct Stage {
    h: Harness,
    owner: Client,
    bob: Client,
    room: ChannelId,
    text: ChannelId,
}

fn stage() -> Stage {
    let (mut h, owner) = Harness::open();
    let room = h.create_channel(owner, ChannelKind::Voice, "room", None);
    let text = h.create_channel(owner, ChannelKind::Text, "words", None);
    let bob = h.join(2, "Bob");
    let plugin = player(MUSIC, "1.0.0", "\"voice\", \"text\"", 2);
    h.play(owner, &plugin, &[room, text]);
    Stage {
        h,
        owner,
        bob,
        room,
        text,
    }
}

fn play(channel: ChannelId) -> Body {
    command(MUSIC, channel, "play")
}

impl Stage {
    fn playing(&self) -> Playing {
        self.h.playing(MUSIC).expect("it runs")
    }

    fn heard(&self) -> Command {
        let playing = self.playing();
        let last = playing.told().commands.last().cloned();
        last.expect("it was given a command")
    }

    fn answers(&mut self, command: u64, answer: Option<Result<v2::PluginText, v2::PluginText>>) {
        let run = self.playing().run;
        self.h.command_is_answered(run, command, answer);
    }

    fn refuses(&mut self, body: Body, code: StatusCode) -> v2::Status {
        let status = self.h.refused_whole(self.bob, body, code);
        assert!(
            self.playing().told().commands.is_empty(),
            "it hears nothing"
        );
        status
    }
}

fn outcome(answer: Option<v2::RunCommandResult>) -> (PluginCommandOutcome, Option<String>) {
    let answer = answer.expect("it is answered");
    let text = answer.text.clone().map(|text| match text.kind {
        Some(Kind::Plain(text)) => text,
        other => panic!("{other:?}"),
    });
    (answer.outcome(), text)
}

#[test]
fn a_command_goes_to_its_plugin_with_all_it_needs_and_its_answer_comes_back_once() {
    let mut s = stage();
    let (text, room) = (s.text.0, s.room.0);
    let member = Member {
        id: s.bob.user.0,
        name: "Bob".to_owned(),
    };
    let asked = s.h.command(s.bob, play(s.text));
    let command = s.heard();
    let bare = Command {
        id: command.id,
        channel: text,
        room: None,
        activity: None,
        member,
        name: "play".to_owned(),
        arguments: "loudly".to_owned(),
    };
    assert_eq!(command, bare);
    assert_eq!(s.h.answer(s.bob, asked), None, "not yet");
    s.answers(command.id, Some(Ok(plain("done"))));
    let answered = (PluginCommandOutcome::Answered, Some("done".to_owned()));
    assert_eq!(outcome(s.h.answer(s.bob, asked)), answered);
    s.answers(command.id, Some(Ok(plain("done"))));
    s.answers(command.id, None);
    assert!(s.h.plugins.answers.is_empty(), "once, and to nobody else");

    // With what runs where he is, and of two the latest.
    let here = s.h.start(s.bob, MUSIC, s.text);
    let later = s.h.start(s.bob, MUSIC, s.text);
    assert!(later > here);
    s.h.command(s.bob, play(s.text));
    let command = s.heard();
    assert_eq!((command.room, command.activity), (None, Some(later)));
    s.answers(command.id, None);
    let there = s.h.start(s.bob, MUSIC, s.room);
    let phone = s.h.join(2, "Bob's phone");
    s.h.join_voice(phone, s.room);
    s.h.command(s.bob, play(s.text));
    let command = s.heard();
    assert_eq!((command.room, command.activity), (Some(room), Some(there)));
    s.answers(command.id, None);
    // A room the plugin is not in says nothing.
    s.h.ok(s.owner, channels(&[s.text]));
    s.h.command(s.bob, play(s.text));
    let command = s.heard();
    assert_eq!((command.room, command.activity), (None, Some(later)));
    s.h.check();
}

#[test]
fn what_a_plugin_says_to_a_command_reaches_the_member_as_it_is() {
    let mut s = stage();
    for (answer, expected) in [
        (
            Some(Err(plain("no such song"))),
            (
                PluginCommandOutcome::Failed,
                Some("no such song".to_owned()),
            ),
        ),
        (None, (PluginCommandOutcome::NoAnswer, None)),
    ] {
        let asked = s.h.command(s.bob, play(s.text));
        let command = s.heard();
        s.answers(command.id, answer);
        assert_eq!(outcome(s.h.answer(s.bob, asked)), expected);
    }
}

#[test]
fn a_command_needs_the_right_the_channel_and_a_plugin_that_has_it() {
    let mut s = stage();
    let everyone = s.h.everyone();
    let deny = |s: &mut Stage, channel, denied| {
        let nothing = Permissions::EMPTY;
        s.h.overwrite_role(s.owner, channel, everyone, nothing, denied);
    };
    for channel in [s.text, s.room] {
        deny(&mut s, channel, Permissions::USE_ACTIVITIES);
        let status = s.refuses(play(channel), StatusCode::PermissionDenied);
        let missing = Permissions::USE_ACTIVITIES.bits();
        assert_eq!(status.missing_permissions, missing);
        deny(&mut s, channel, Permissions::VIEW_CHANNEL);
        s.refuses(play(channel), StatusCode::NotFound);
        deny(&mut s, channel, Permissions::CONNECT);
    }
    let status = s.refuses(play(s.room), StatusCode::PermissionDenied);
    assert_eq!(status.missing_permissions, Permissions::CONNECT.bits());

    let general = s.h.channel("general");
    s.refuses(play(general), StatusCode::NotFound);
    s.refuses(command(MUSIC, s.text, "stop"), StatusCode::NotFound);
    s.refuses(command(MUSIC, s.text, ""), StatusCode::Invalid);
    let nobody = command("org.example.other", s.text, "play");
    s.refuses(nobody, StatusCode::NotFound);

    // One that does not run at the moment has nobody to answer.
    let run = s.h.plugin_run(MUSIC);
    s.h.plugin_became(MUSIC, run, failed(Some(s.h.now)));
    s.h.refused_whole(s.bob, play(s.text), StatusCode::NotFound);
    // And one that is behind takes no more.
    s.h.plugin_became(MUSIC, run, runs_and_hears(NOTHING, |_| Err(Busy)));
    let full = StatusCode::LimitExceeded;
    for _ in 0..=MAX_PLUGIN_COMMANDS_UNDER_WAY {
        let status = s.h.refused_whole(s.bob, play(s.text), full);
        assert!(status.message.contains("the plugin"), "{}", status.message);
    }
}

#[test]
fn a_member_has_two_commands_under_way_with_all_their_devices() {
    let mut s = stage();
    let first = s.h.command(s.bob, play(s.text));
    let id = s.heard().id;
    let phone = s.h.join(2, "Bob's phone");
    s.h.command(phone, play(s.text));
    let full = StatusCode::LimitExceeded;
    for device in [s.bob, phone] {
        s.h.refused_whole(device, play(s.text), full);
    }
    s.h.command(s.owner, play(s.text));
    // Who connects anew has no more of them.
    s.h.disconnect(phone);
    let phone = s.h.join(2, "Bob's phone");
    s.h.refused_whole(phone, play(s.text), full);
    s.answers(id, None);
    assert_eq!(
        outcome(s.h.answer(s.bob, first)).0,
        PluginCommandOutcome::NoAnswer
    );
    s.h.command(phone, play(s.text));
}

#[test]
fn who_is_gone_gets_no_answer_and_nobody_gets_it_instead() {
    let mut s = stage();
    s.h.command(s.bob, play(s.text));
    let command = s.heard();
    s.h.disconnect(s.bob);
    s.h.join(2, "Bob again");
    s.answers(command.id, Some(Ok(plain("done"))));
    assert!(s.h.plugins.answers.is_empty());

    let ada = s.h.join(3, "Ada");
    s.h.command(ada, play(s.text));
    let command = s.heard();
    let leave = Body::LeaveServer(v2::LeaveServer {});
    s.h.ok(ada, leave);
    s.answers(command.id, Some(Ok(plain("done"))));
    assert!(s.h.plugins.answers.is_empty());
    s.h.check();
}

/// Whatever ends a run ends what it did not answer, and that is said at once.
#[test]
fn a_command_whose_plugin_is_gone_is_answered_at_once() {
    type End = fn(&mut Stage);
    let ends: [End; 3] = [
        |s| drop(s.h.ok(s.owner, enable(false))),
        |s| drop(s.h.ok(s.owner, remove(false))),
        |s| {
            let newer = player(MUSIC, "1.1.0", "\"text\"", 1);
            s.h.install(s.owner, &newer);
        },
    ];
    for end in ends {
        let mut s = stage();
        let asked = s.h.command(s.bob, play(s.text));
        let (playing, command) = (s.playing(), s.heard());
        end(&mut s);
        let none = (PluginCommandOutcome::NoAnswer, None);
        assert_eq!(outcome(s.h.answer(s.bob, asked)), none);
        let late = Some(Ok(plain("late")));
        s.h.command_is_answered(playing.run, command.id, late);
        assert!(s.h.plugins.answers.is_empty(), "it is too late");
        s.h.check();
    }
}

/// A run answers its own commands and no others.
#[test]
fn an_answer_counts_only_from_the_run_that_was_asked() {
    let mut s = stage();
    let other = "org.example.other";
    let plugin = player(other, "1.0.0", "\"text\"", 1);
    let another = s.h.play(s.owner, &plugin, &[s.text]);
    let asked = s.h.command(s.bob, play(s.text));
    let command = s.heard();
    let words = Some(Ok(plain("mine")));
    s.h.command_is_answered(another.run, command.id, words.clone());
    assert_eq!(s.h.answer(s.bob, asked), None);
    s.answers(command.id, words);
    assert_eq!(
        outcome(s.h.answer(s.bob, asked)).0,
        PluginCommandOutcome::Answered
    );
}
