//! The voices in a room while plugins take what they can get.

use core::time::Duration;
use std::time::Instant;

use parties_proto::ids::TrackId;
use parties_proto::media::datagram::{AudioFlags, AudioHeader, Datagram};

use super::activities::{
    NO_ANSWER, answer, as_fast_as_it_goes, command, give, plays, result, started,
};
use super::runs::{turned_on, until_logged};
use super::*;

const BUSY: &str = "org.example.busy";
/// A packet of a voice.
const PACKET: Duration = Duration::from_millis(20);

/// Says one packet, and how long it took until the other heard it.
async fn spoken(speaker: &Raw, listener: &Raw, track: u32, seq: u16) -> Duration {
    let header = AudioHeader {
        track: TrackId(track),
        seq,
        timestamp: u32::from(seq) * 960,
        flags: AudioFlags::default(),
        level: 30,
    };
    let begin = Instant::now();
    let connection = &speaker.session.connection;
    connection.send_audio(&header, &[1, 2, 3, 4]).expect("sent");
    loop {
        assert!(begin.elapsed() < wire::STEP, "packet {seq} never came");
        let datagram = soon(listener.session.connection.read_datagram()).await;
        let datagram = datagram.expect("the connection is open");
        if let Ok(Datagram::Audio(audio)) = datagram.decode()
            && audio.header.seq == seq
        {
            return begin.elapsed();
        }
    }
}

/// Everything of the server but its plugins shares one thread here, so that
/// whatever a plugin or the compiler holds up holds up the voice. Waiting for
/// the compiler once would take as long as the compiler does.
#[tokio::test]
async fn a_voice_is_heard_while_one_plugin_loops_and_another_is_compiled() {
    let dir = TempDir::new("plugin-voice");
    let server = start(dir.path(), test_limits());
    let mut owner = claim(&server, OWNER).await;
    let code = wire::code(&owner.create_code().await);
    let mut bob = sign_in(&server, 2, Some(code)).await.expect("a member");
    let room = owner.channel("General");
    owner.join_voice(room).await;
    bob.join_voice(room).await;
    let track = bob.publish(v2::TrackKind::Voice).await;
    turned_on(&mut owner, BUSY, "hush", "say ready;strain loop").await;
    until_logged(&mut owner, BUSY, "say ready").await;
    turned_on(&mut owner, MUSIC, "hush", "").await;

    let notes = dir.path().join("plugins").join("notes");
    let noted = || std::fs::read_to_string(&notes).unwrap_or_default();
    let is_preparing = || {
        let text = noted();
        serde_json::from_str(&text).map(|notes: serde_json::Value| notes["preparing"].is_array())
    };
    // The answer that it is on may come before the note.
    let begin = Instant::now();
    while !matches!(is_preparing(), Ok(true)) {
        assert!(begin.elapsed() < wire::STEP, "it is not compiled");
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    let begin = Instant::now();
    let mut delays = Vec::new();
    // The notes are not there for a moment while they are replaced.
    while !matches!(is_preparing(), Ok(false)) {
        assert!(begin.elapsed() < LONG, "it is still compiled: {}", noted());
        let seq = u16::try_from(delays.len()).expect("a short time");
        delays.push(spoken(&bob, &owner, track, seq).await);
        tokio::time::sleep(PACKET).await;
    }
    let compiled = begin.elapsed();
    let longest = *delays.iter().max().expect("a packet");
    assert!(delays.len() >= 3, "{delays:?} in {compiled:?}");
    assert!(longest * 3 < compiled, "{longest:?} of {compiled:?}");
    soon(server.server.shutdown()).await.expect("stopped");
}

/// The same thread for everything, and a plugin that hears nothing while it
/// reckons: what is meant for it waits, and nobody waits for it.
#[tokio::test]
async fn a_plugin_that_loops_holds_up_neither_voice_nor_chat_nor_its_own_activities() {
    let dir = TempDir::new("plugin-slow");
    let server = start(dir.path(), as_fast_as_it_goes());
    let mut owner = claim(&server, OWNER).await;
    let code = wire::code(&owner.create_code().await);
    let mut bob = sign_in(&server, 2, Some(code)).await.expect("a member");
    let (room, text) = (owner.channel("General"), owner.channel("general"));
    owner.join_voice(room).await;
    bob.join_voice(room).await;
    let track = bob.publish(v2::TrackKind::Voice).await;
    plays(&mut owner, &[text]).await;

    let mut phone = sign_in(&server, 2, None).await.expect("a member");
    give(&mut phone, 1001, command(text, "obey", "strain loop")).await;
    let answered = tokio::spawn(async move { answer(&mut phone).await });
    let begin = Instant::now();
    let mut delays = Vec::new();
    while !answered.is_finished() {
        let seq = u16::try_from(delays.len()).expect("a short time");
        let heard = spoken(&bob, &owner, track, seq).await;
        let asked = Instant::now();
        let id = started(&mut owner, text).await;
        owner.ok(super::activities::end(id)).await;
        let word = v2::SendMessage {
            channel_id: text,
            text: format!("word {seq}"),
            ..Default::default()
        };
        owner.ok(Body::SendMessage(word)).await;
        delays.push(heard.max(asked.elapsed()));
        // So many messages a second does nobody write.
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    let looped = begin.elapsed();
    let answer = answered.await.expect("it waited");
    assert_eq!(result(answer.payload), NO_ANSWER);
    let longest = *delays.iter().max().expect("a packet");
    assert!(delays.len() >= 3, "{delays:?} in {looped:?}");
    assert!(longest * 3 < looped, "{longest:?} of {looped:?}");
    soon(server.server.shutdown()).await.expect("stopped");
}
