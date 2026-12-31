//! Activities and commands of plugins on the wire
//! (`docs/architecture/21-plugins.md` section 6): the bytes of the messages and
//! what their texts may hold.

mod common;

use common::{fixtures, hex};
use parties_proto::limits::{
    MAX_ACTIVITIES, MAX_ACTIVITY_STATUS_CHARS, MAX_CONTROL_FRAME_LEN, MAX_PLUGIN_ANSWER_CHARS,
    MAX_PLUGIN_COMMAND_ARGUMENT_CHARS, MAX_PLUGIN_COMMAND_LEN, MAX_PLUGIN_TEXT_ARGUMENTS,
    MAX_PLUGIN_TEXT_KEY_CHARS,
};
use parties_proto::plugins::{
    PluginError, check_activity, check_answer, check_answer_text, check_command, check_status,
};
use parties_proto::prost::Message as _;
use parties_proto::snapshot::{ReadyAssembler, ReadyFrames};
use parties_proto::v2::{
    ActivityStatus, ClientFrame, EndActivity, PluginArgument, PluginCommandOutcome, PluginMessage,
    PluginMoment, PluginText, PluginTimed, Ready, Response, RunCommand, RunCommandResult,
    ServerFrame, StartActivity, client_frame::Body, plugin_argument::Value, plugin_text::Kind,
    response::Payload, server_frame,
};

fn request(request_id: u32, body: Body) -> Vec<u8> {
    let frame = ClientFrame {
        request_id,
        reason: String::new(),
        body: Some(body),
    };
    frame.encode_to_vec()
}

fn command(name: &str, arguments: &str) -> RunCommand {
    RunCommand {
        plugin_id: "a.b".to_owned(),
        channel_id: 7,
        name: name.to_owned(),
        arguments: arguments.to_owned(),
    }
}

#[test]
fn the_requests_have_these_bytes() {
    // start_activity = 263: key ba 10.
    let start = Body::StartActivity(StartActivity {
        plugin_id: "a.b".to_owned(),
        channel_id: 7,
    });
    assert_eq!(
        request(1, start),
        hex("08 01 ba 10 07 0a 03 61 2e 62 10 07")
    );
    // end_activity = 264: key c2 10.
    let end = Body::EndActivity(EndActivity { activity_id: 300 });
    assert_eq!(request(2, end), hex("08 02 c2 10 03 08 ac 02"));
    // run_command = 265: key ca 10.
    let run = Body::RunCommand(command("p", "x y"));
    assert_eq!(
        request(3, run),
        hex("08 03 ca 10 0f 0a 03 61 2e 62 10 07 1a 01 70 22 03 78 20 79")
    );
}

#[test]
fn a_command_has_a_name_and_so_much_behind_it() {
    let name = "p".repeat(MAX_PLUGIN_COMMAND_LEN);
    // Counted in characters: these have four bytes each.
    let arguments = "\u{1F0A1}".repeat(MAX_PLUGIN_COMMAND_ARGUMENT_CHARS);
    assert_eq!(check_command(&command(&name, &arguments)), Ok(()));
    assert_eq!(check_command(&command("p", "")), Ok(()));
    assert!(matches!(
        check_command(&command("", "")),
        Err(PluginError::Missing("the name of the command"))
    ));
    assert!(matches!(
        check_command(&command(&format!("{name}p"), "")),
        Err(PluginError::TooLong { .. })
    ));
    let long = "p".repeat(MAX_PLUGIN_COMMAND_ARGUMENT_CHARS + 1);
    assert!(matches!(
        check_command(&command("p", &long)),
        Err(PluginError::TooManyChars { found: 1001, .. })
    ));
    let nobody = RunCommand {
        plugin_id: String::new(),
        ..command("p", "")
    };
    assert!(matches!(
        check_command(&nobody),
        Err(PluginError::Missing(_))
    ));
}

fn plain(chars: usize) -> PluginText {
    PluginText {
        kind: Some(Kind::Plain("\u{e9}".repeat(chars))),
    }
}

fn message(id: usize, arguments: Vec<PluginArgument>) -> PluginText {
    PluginText {
        kind: Some(Kind::Message(PluginMessage {
            id: "m".repeat(id),
            arguments,
        })),
    }
}

fn argument(name: usize, value: Value) -> PluginArgument {
    PluginArgument {
        name: "n".repeat(name),
        value: Some(value),
    }
}

fn moment(at_ms: u64, part: i32) -> PluginArgument {
    argument(1, Value::Moment(PluginMoment { at_ms, part }))
}

/// The texts a plugin may give where `most` characters fit, and those it may
/// not.
fn texts(most: usize) -> (Vec<PluginText>, Vec<PluginText>) {
    let key = MAX_PLUGIN_TEXT_KEY_CHARS;
    let text = |chars: usize| Value::Text("\u{e9}".repeat(chars));
    let numbers = |count| vec![argument(1, Value::Number(1.0)); count];
    let good = vec![
        plain(most),
        message(key, vec![argument(key, text(most))]),
        message(1, numbers(MAX_PLUGIN_TEXT_ARGUMENTS)),
        // Of a kind a later version has.
        message(1, vec![PluginArgument::default()]),
        message(1, vec![moment(0, 0), moment(253_402_300_799_999, 3)]),
        // A part of it a later version has.
        message(1, vec![moment(1, 99)]),
    ];
    let bad = vec![
        PluginText::default(),
        plain(most + 1),
        message(key + 1, vec![]),
        message(1, vec![argument(key + 1, text(1))]),
        message(1, vec![argument(1, text(most + 1))]),
        message(1, numbers(MAX_PLUGIN_TEXT_ARGUMENTS + 1)),
        message(1, vec![argument(1, Value::Number(f64::NAN))]),
        message(1, vec![argument(1, Value::Number(f64::INFINITY))]),
        // The first one of the year 10000.
        message(1, vec![moment(253_402_300_800_000, 1)]),
        message(1, vec![moment(u64::MAX, 1)]),
    ];
    (good, bad)
}

#[test]
fn a_status_is_a_text_that_fits_a_line() {
    let status = |text: Option<PluginText>| ActivityStatus {
        text,
        progress: None,
    };
    let playing = fixtures::plugins::playing();
    let with = |text| {
        let mut activity = playing.clone();
        activity.status = Some(status(text));
        activity
    };
    let (good, bad) = texts(MAX_ACTIVITY_STATUS_CHARS);
    for text in good {
        assert_eq!(check_status(&status(Some(text.clone()))), Ok(()));
        assert_eq!(check_activity(&with(Some(text))), Ok(()));
    }
    for text in bad.into_iter().map(Some).chain([None]) {
        assert!(check_status(&status(text.clone())).is_err(), "{text:?}");
        assert!(check_activity(&with(text)).is_err());
    }
    let mut silent = playing.clone();
    silent.status = None;
    assert_eq!(check_activity(&silent), Ok(()));
    silent.plugin_id.clear();
    assert!(check_activity(&silent).is_err());
}

#[test]
fn what_passes_ends_after_its_start_and_stands_still_in_between() {
    let timed = |start_ms, end_ms, paused_at_ms| {
        check_status(&ActivityStatus {
            text: Some(plain(1)),
            progress: Some(PluginTimed {
                start_ms,
                end_ms,
                paused_at_ms,
            }),
        })
    };
    let good = [None, Some(10), Some(15), Some(20)];
    for paused in good {
        assert_eq!(timed(10, 20, paused), Ok(()), "{paused:?}");
    }
    assert_eq!(timed(10, 10, Some(10)), Ok(()), "nothing long");
    assert_eq!(timed(0, u64::MAX, Some(u64::MAX)), Ok(()));
    let bad = [
        (10, 9, None),
        (10, 9, Some(10)),
        (10, 20, Some(9)),
        (10, 20, Some(21)),
    ];
    for (start, end, paused) in bad {
        let checked = timed(start, end, paused);
        assert_eq!(
            checked,
            Err(PluginError::BadTime),
            "{start} {end} {paused:?}"
        );
    }
}

#[test]
fn an_answer_has_its_text_unless_there_is_none() {
    use PluginCommandOutcome::{Answered, Failed, NoAnswer};
    let answer = |outcome: PluginCommandOutcome, text| {
        check_answer(&RunCommandResult {
            outcome: outcome.into(),
            text,
        })
    };
    let (good, bad) = texts(MAX_PLUGIN_ANSWER_CHARS);
    for text in good {
        assert_eq!(check_answer_text(&text), Ok(()));
        assert_eq!(answer(Answered, Some(text)), Ok(()));
    }
    for text in bad {
        assert!(check_answer_text(&text).is_err());
        assert!(answer(Failed, Some(text)).is_err());
    }
    assert_eq!(answer(NoAnswer, None), Ok(()));
    for outcome in [Answered, Failed] {
        assert!(matches!(
            answer(outcome, None),
            Err(PluginError::Missing(_))
        ));
    }
}

/// The largest message there is has its arguments each as long as they may be.
fn largest(chars: usize) -> PluginText {
    let text = "\u{1F0A1}".repeat(chars);
    let arguments = vec![argument(MAX_PLUGIN_TEXT_KEY_CHARS, Value::Text(text)); 8];
    message(MAX_PLUGIN_TEXT_KEY_CHARS, arguments)
}

#[test]
fn as_many_activities_as_there_can_be_reach_a_client() {
    let mut activity = fixtures::plugins::playing();
    activity.plugin_id = "x".repeat(64);
    activity.status.as_mut().expect("a status").text = Some(largest(MAX_ACTIVITY_STATUS_CHARS));
    assert_eq!(check_activity(&activity), Ok(()));
    let ready = Ready {
        activities: vec![activity; MAX_ACTIVITIES],
        party_time_ms: u64::MAX,
        ..fixtures::ready()
    };
    let frames = ReadyFrames::split(ready.clone()).expect("within what a client takes");
    assert!(frames.len() > 1);
    let mut assembler = ReadyAssembler::new();
    let mut whole = None;
    for frame in frames.frames() {
        assert!(whole.is_none(), "a frame behind the last");
        whole = assembler.push(part(frame)).expect("within the limits");
    }
    assert_eq!(whole, Some(ready));
}

/// The part of a snapshot a frame carries.
fn part(frame: &[u8]) -> Ready {
    use parties_proto::v2::{ServerHandshake, server_handshake};
    let mut stream = bytes::BytesMut::from(frame);
    let codec = parties_proto::frame::FrameCodec::CONTROL;
    let body = codec.decode(&mut stream).expect("a frame");
    let handshake = ServerHandshake::decode(body.expect("a whole one")).expect("a message");
    match handshake.kind {
        Some(server_handshake::Kind::Ready(ready)) => ready,
        other => panic!("a part of a snapshot, not {other:?}"),
    }
}

#[test]
fn the_longest_answer_fits_a_frame() {
    let result = RunCommandResult {
        outcome: PluginCommandOutcome::Answered.into(),
        text: Some(largest(MAX_PLUGIN_ANSWER_CHARS)),
    };
    assert_eq!(check_answer(&result), Ok(()));
    let response = Response {
        request_id: u32::MAX,
        status: None,
        payload: Some(Payload::RunCommand(result)),
    };
    let frame = ServerFrame {
        kind: Some(server_frame::Kind::Response(response)),
    };
    assert!(frame.encoded_len() <= MAX_CONTROL_FRAME_LEN);
}
