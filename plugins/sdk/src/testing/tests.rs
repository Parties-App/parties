//! What the party in a test refuses, as a server does.

use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use parties_proto::limits::{
    DEFAULT_MAX_MESSAGE_CHARS, MAX_ACTIVITIES_STARTED, MAX_ACTIVITY_STATUS_CHARS,
    MAX_PAGE_PICTURE_LEN, MAX_PAGE_PICTURE_SIDE, MAX_PAGE_PICTURES, MAX_PAGE_PICTURES_LEN,
    MAX_PLUGIN_ANSWER_CHARS,
};

use super::{TestParty, TestServer, read};
use crate::message::{SendError, Talk};
use crate::server::{
    Command, Event, EventOf, FileError, Party, PictureError, PostError, RoleAnswer, ServerPart,
    StartError,
};
use crate::text::{Timed, message, timed};

struct Words;

impl Talk for Words {
    type FromPage = String;
    type FromServer = String;
}

/// Writes down what it hears, and answers no command by itself.
struct Ear {
    heard: Vec<&'static str>,
    commands: Vec<Command>,
}

impl ServerPart for Ear {
    type Talk = Words;
    type Alarm = ();

    fn start(_party: &mut Party<Self>) -> crate::Result<Self> {
        Ok(Self {
            heard: Vec::new(),
            commands: Vec::new(),
        })
    }

    async fn hear(&mut self, event: EventOf<Self>, _party: &mut Party<Self>) -> crate::Result {
        self.heard.push(event.name());
        if let Event::Command(command) = event {
            self.commands.push(command);
        }
        Ok(())
    }
}

/// With a voice channel 1, a channel 2 and an activity in 1.
fn server() -> (TestServer<Ear>, u64) {
    let party = TestParty::new().channel(2, "Chat", false);
    let mut server = TestServer::new(party.channel(3, "Other room", true));
    let activity = server.start_activity(1, 1).expect("an activity");
    (server, activity)
}

fn party(server: &TestServer<Ear>) -> &Party<Ear> {
    server.stage_for_tests().party()
}

fn now<T>(future: impl Future<Output = T>) -> T {
    match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(done) => done,
        Poll::Pending => panic!("nobody waits in a test"),
    }
}

/// As much of a PNG as says how large it is.
fn png(side: u32, len: usize) -> Vec<u8> {
    let mut data = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    data.extend_from_slice(&side.to_be_bytes());
    data.extend_from_slice(&side.to_be_bytes());
    data.extend_from_slice(&[8, 6, 0, 0, 0]);
    data.resize(len.max(data.len()), 0);
    data
}

#[test]
fn nothing_is_said_to_an_activity_that_is_over() {
    let (mut server, activity) = server();
    let view = server.open(activity, 1);
    let all = party(&server).send_all(activity, &"hello".to_owned());
    assert_eq!(all, Ok(()));
    assert_eq!(server.told(view), ["hello"]);
    server.end_activity(activity);
    let party = party(&server);
    let all = party.send_all(activity, &"hello".to_owned());
    assert_eq!(all, Err(SendError::Closed));
    let one = party.send(view, &"hello".to_owned());
    assert_eq!(one, Err(SendError::Closed));
    let picture = party.set_picture(activity, "cover", &png(8, 0));
    assert_eq!(picture, Err(PictureError::Invalid));
}

#[test]
fn a_picture_is_one_a_client_can_show() {
    let (server, activity) = server();
    let set = |name: &str, picture: &[u8]| party(&server).set_picture(activity, name, picture);
    let largest = png(MAX_PAGE_PICTURE_SIDE, MAX_PAGE_PICTURE_LEN);
    assert_eq!(set("cover", &largest), Ok(()));
    let long = "n".repeat(129);
    for (name, picture) in [
        ("cover", b"no picture at all".to_vec()),
        ("cover", png(MAX_PAGE_PICTURE_SIDE + 1, 0)),
        ("cover", png(0, 0)),
        ("cover", png(8, MAX_PAGE_PICTURE_LEN + 1)),
        ("", png(8, 0)),
        ("a\u{202e}b", png(8, 0)),
        (&long, png(8, 0)),
    ] {
        assert_eq!(set(name, &picture), Err(PictureError::Invalid), "{name}");
    }
    assert_eq!(server.party().picture(activity, "cover"), Some(largest));
    party(&server).remove_picture(activity, "cover");
    assert_eq!(server.party().picture(activity, "cover"), None);
}

#[test]
fn there_are_so_many_pictures_of_an_activity_and_so_much_of_all() {
    let (mut server, first) = server();
    let second = server.start_activity(2, 2).expect("another one");
    let set = |activity, number: usize, len| {
        party(&server).set_picture(activity, &number.to_string(), &png(8, len))
    };
    for number in 0..MAX_PAGE_PICTURES {
        assert_eq!(set(first, number, 0), Ok(()));
    }
    let one_more = set(first, MAX_PAGE_PICTURES, 0);
    assert_eq!(one_more, Err(PictureError::TooMany));
    assert_eq!(set(first, 0, 0), Ok(()), "one takes the place of another");

    let fit = MAX_PAGE_PICTURES_LEN / MAX_PAGE_PICTURE_LEN;
    for number in 0..fit - 1 {
        assert_eq!(set(second, number, MAX_PAGE_PICTURE_LEN), Ok(()));
    }
    // The small ones of the first take the rest.
    let last = set(second, fit, MAX_PAGE_PICTURE_LEN);
    assert_eq!(last, Err(PictureError::TooMany));
}

#[test]
fn a_line_is_mended_or_left_out_with_a_word_in_the_log() {
    let (server, activity) = server();
    let status = || server.party().status(activity);
    let party = party(&server);
    let wrong = Timed {
        start_ms: 9,
        end_ms: 5,
        paused_at_ms: Some(1),
    };
    party.set_status(activity, "ж".repeat(1000), Some(wrong));
    let cut = "ж".repeat(MAX_ACTIVITY_STATUS_CHARS);
    assert_eq!(status(), Some(cut.clone()));
    assert!(server.party().log().is_empty());

    party.set_status(activity, message("x".repeat(65)), Some(timed(1, 2)));
    assert_eq!(status(), Some(cut), "the line of before stays");
    let log = server.party().log();
    assert!(
        log[0].starts_with("a status line was not shown:"),
        "{log:?}"
    );
    party.clear_status(activity);
    assert_eq!(status(), None);
}

#[test]
fn a_plugin_starts_an_activity_for_somebody_who_may_have_one() {
    let (mut server, _) = server();
    let start = |server: &TestServer<Ear>, channel, by| party(server).start_activity(channel, by);
    assert_eq!(start(&server, 9, 7), Err(StartError::NoSuchChannel));
    assert_eq!(start(&server, 3, 7), Err(StartError::NotAllowed));
    server.join_voice(1, 7);
    assert_eq!(start(&server, 3, 7), Err(StartError::NotAllowed));
    assert_eq!(start(&server, 1, 7), Err(StartError::Running));
    server.join_voice(3, 7);
    assert!(start(&server, 3, 7).is_ok());
    // Nobody has to be anywhere for a channel to write in.
    server.party().leave(8);
    assert_eq!(start(&server, 2, 8), Err(StartError::NotAllowed));
    assert!(start(&server, 2, 7).is_ok());

    let all = (10..20).fold(TestParty::new(), |all, id| all.channel(id, "Chat", false));
    let server = TestServer::new(all);
    for channel in 10..10 + MAX_ACTIVITIES_STARTED as u64 {
        assert!(start(&server, channel, 7).is_ok());
    }
    assert_eq!(start(&server, 19, 7), Err(StartError::TooMany));
}

#[test]
fn who_is_gone_is_nobody() {
    let members = [1, 2, 7];
    let (mut server, _) = server();
    for member in members {
        server.join_voice(1, member);
    }
    let all = server.party().clone().role("dealers", &members);
    all.leave(2);
    let party = party(&server);
    let ids = |members: Vec<crate::Member>| members.iter().map(|one| one.id).collect::<Vec<_>>();
    assert_eq!(ids(party.members(&[7, 2, 1, 7])), [7, 1]);
    assert_eq!(ids(party.in_voice(1)), [1, 7]);
    assert_eq!(party.has_role_of(2, "dealers"), RoleAnswer::No);
    assert_eq!(party.has_role_of(1, "dealers"), RoleAnswer::Yes);
    assert_eq!(party.has_role_of(1, "others"), RoleAnswer::NotSet);
}

#[test]
fn a_command_is_answered_once_and_in_ten_seconds() {
    let (mut server, activity) = server();
    server.join_voice(1, 7);
    for name in ["first", "second"] {
        assert_eq!(server.command(2, 7, name, ""), None);
    }
    let [first, second] = &server.part().commands[..] else {
        panic!("two commands were given");
    };
    // The activity of the room they are in, for the channel has none.
    let near = (first.channel, first.room, first.activity);
    assert_eq!(near, (2, Some(1), Some(activity)));
    let (first, second) = (first.id, second.id);

    let wrong = Ok(message("x".repeat(65)).into());
    assert!(!party(&server).answer(first, wrong));
    let log = server.party().log();
    assert!(
        log[0].starts_with("the answer to a command was not given:"),
        "{log:?}"
    );
    server.pass(9_999);
    assert!(party(&server).answer(first, Ok("x".repeat(5000).into())));
    assert!(!party(&server).answer(first, Ok("again".into())));
    server.pass(1);
    assert!(!party(&server).answer(second, Err("too late".into())));
    let answers = server.late_answers();
    let [Ok(only)] = &answers[..] else {
        panic!("{answers:?}");
    };
    assert_eq!(read(only), "x".repeat(MAX_PLUGIN_ANSWER_CHARS));
    assert!(server.late_answers().is_empty());
}

#[test]
fn a_message_of_the_plugin_is_one_the_chat_takes() {
    let (server, _) = server();
    let party = party(&server);
    let post = |channel, text: &str| now(party.post(channel, text));
    let longest = "ж".repeat(DEFAULT_MAX_MESSAGE_CHARS as usize);
    let id = post(2, &longest).expect("it is written");
    let long = format!("{longest}!");
    for text in ["", " \n", "a\0b", &long] {
        assert!(matches!(post(2, text), Err(PostError::Invalid)), "{text:?}");
    }
    assert!(matches!(post(9, "x"), Err(PostError::NoSuchChannel)));
    assert!(now(party.delete(id)).is_ok());
    let again = now(party.delete(id));
    assert!(matches!(again, Err(PostError::NoSuchChannel)));
}

#[test]
fn what_does_not_change_is_not_heard_of() {
    let (mut server, _) = server();
    server.leave_voice(1, 7);
    server.join_voice(1, 7);
    server.join_voice(1, 7);
    server.join_voice(3, 7);
    server.leave_voice(3, 7);
    let expected = ["voice joined", "voice left", "voice joined", "voice left"];
    assert_eq!(server.part().heard[2..], expected);
}

#[test]
fn a_page_that_says_more_than_one_may_is_closed() {
    let (mut server, activity) = server();
    let view = server.open(activity, 7);
    server.say_bytes(view, &vec![0; crate::client::MAX_MESSAGE_LEN + 1]);
    assert_eq!(server.part().heard.last(), Some(&"page closed"));
    let said = party(&server).send(view, &"hello".to_owned());
    assert_eq!(said, Err(SendError::Closed));
}

#[test]
#[should_panic(expected = "there is no activity 9 to open")]
fn nobody_opens_what_is_not_there() {
    server().0.open(9, 1);
}

#[test]
#[should_panic(expected = "the plugin is not on for a channel 9")]
fn nothing_happens_in_a_channel_the_plugin_is_not_on_for() {
    server().0.chat(9, 1, "hello");
}

#[test]
fn nothing_is_kept_outside_of_the_folder() {
    let (server, _) = server();
    let party = party(&server);
    let kept = party.save("../x", &1_u8);
    assert!(matches!(kept, Err(FileError::Name(name)) if name == "../x"));
    let read = party.load::<u8>("../x");
    assert!(matches!(read, Err(FileError::Name(_))));
    party.save("x", &1_u8).expect("it is kept");
    assert_eq!(party.load("x").expect("it is read"), Some(1_u8));
}
