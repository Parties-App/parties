//! What a client fetches of a plugin (`docs/architecture/21-plugins.md`
//! section 7): that it is what the package holds, who gets it and who does
//! not, and what an update and a removal do to a download.

use parties_plugin_api::{Package, Parts};
use parties_proto::codes::StreamResetCode;
use parties_proto::limits::{MAX_FILE_STREAMS, TRANSFER_CHUNK_LEN, UNI_STREAM_RECEIVE_WINDOW};
use parties_proto::transfer::Download;
use parties_proto::v2::download_reply;
use parties_transport::{ClientConfig, ClientEndpoint, FrameReadError, RecvStream, StreamError};

use super::runs::until_logged;
use super::voice::spoken;
use super::wire::{code, start_without_plugins};
use super::*;

/// What comes on a download stream: one frame, then the bytes.
struct Replies {
    stream: RecvStream,
    buffer: BytesMut,
}

/// A plugin with a face, pictures and code.
fn whole(version: &str, picture: u64, len: usize) -> TestPlugin {
    let plugin = TestPlugin::new(MUSIC, version).with_client();
    plugin.with_picture("cover.png", len, picture)
}

fn parts(plugin: &TestPlugin) -> Parts {
    let package = Package::read(&plugin.pack()).expect("a package");
    package.parts().clone()
}

fn part_of(plugin: &str, sha512: &[u8; 64]) -> Download {
    Download::PluginPart {
        plugin: plugin.to_owned(),
        sha512: *sha512,
    }
}

/// Opens a download stream that names this.
async fn ask(by: &Raw, header: &v2::DownloadHeader) -> Replies {
    let opened = soon(by.session.connection.open_stream(StreamType::Download)).await;
    let (mut send, recv) = opened.expect("a download stream");
    let mut bytes = BytesMut::new();
    transfer::open(header, &mut bytes).expect("a header");
    // The stream has its type already. One that is over its limit is reset
    // before it is written to.
    let _ = soon(send.write_all(&bytes.split_off(1))).await;
    let _ = send.finish();
    Replies {
        stream: recv,
        buffer: BytesMut::new(),
    }
}

/// The first word of the server, or the code it reset the stream with.
async fn first(replies: &mut Replies) -> Result<download_reply::Kind, StreamResetCode> {
    loop {
        let reply = FrameCodec::TRANSFER.decode_message::<v2::DownloadReply>(&mut replies.buffer);
        if let Some(reply) = reply.expect("a frame") {
            return Ok(reply.kind.expect("an answer"));
        }
        match soon(replies.stream.read_chunk(TRANSFER_CHUNK_LEN)).await {
            Ok(Some(chunk)) => replies.buffer.extend_from_slice(&chunk),
            Err(StreamError::Reset(code)) => return Err(code),
            other => panic!("{other:?}"),
        }
    }
}

/// Reads the rest of a download that was accepted.
async fn rest(mut replies: Replies) -> Vec<u8> {
    let mut bytes = replies.buffer.to_vec();
    loop {
        let chunk = soon(replies.stream.read_chunk(TRANSFER_CHUNK_LEN)).await;
        match chunk.expect("it comes to its end") {
            Some(chunk) => bytes.extend_from_slice(&chunk),
            None => return bytes,
        }
    }
}

/// The bytes of a part from an offset on, or the status of the refusal.
async fn fetch(by: &Raw, file: &Download, offset: u64) -> Result<Vec<u8>, StatusCode> {
    let mut replies = ask(by, &file.header(offset)).await;
    match first(&mut replies).await.expect("no reset") {
        download_reply::Kind::Accepted(accepted) => {
            assert_eq!(accepted.offset, offset);
            let bytes = rest(replies).await;
            assert_eq!(accepted.size, offset + bytes.len() as u64);
            Ok(bytes)
        }
        download_reply::Kind::Refused(status) => {
            assert!(rest(replies).await.is_empty(), "nothing follows");
            Err(status.code())
        }
    }
}

/// The files of the parts of the plugin.
fn kept_parts(dir: &TempDir) -> Vec<String> {
    let folder = std::fs::read_dir(place(dir).join("parts")).expect("the parts");
    let names = folder.map(|entry| entry.expect("an entry").file_name());
    let mut names: Vec<_> = names
        .map(|name| name.into_string().expect("a hash"))
        .collect();
    names.sort();
    names
}

fn names(parts: &Parts) -> Vec<String> {
    let all = [
        Some(&parts.face),
        parts.assets.as_ref(),
        parts.code.as_ref(),
    ];
    let hex = |part: &parties_plugin_api::Part| {
        let bytes = part.sha512().iter();
        bytes.map(|byte| format!("{byte:02x}")).collect::<String>()
    };
    let mut names: Vec<_> = all.into_iter().flatten().map(hex).collect();
    names.sort();
    names
}

async fn friend_of(server: &TestServer, owner: &mut Raw) -> Raw {
    let code = code(&owner.create_code().await);
    sign_in(server, 2, Some(code)).await.expect("a member")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn every_member_gets_every_part_of_what_is_installed_and_nothing_else() {
    let dir = TempDir::new("plugin-parts");
    let server = start(dir.path(), test_limits());
    let mut owner = claim(&server, OWNER).await;
    let friend = friend_of(&server, &mut owner).await;
    let plugin = whole("1.0.0", 1, 100_000);
    let had = parts(&plugin);
    let face = part_of(MUSIC, had.face.sha512());
    assert_eq!(fetch(&friend, &face, 0).await, Err(StatusCode::NotFound));
    install(&mut owner, &plugin.pack())
        .await
        .expect("installed");

    let (assets, code) = (had.assets.as_ref(), had.code.as_ref());
    let all = [Some(&had.face), assets, code].map(|part| part.expect("a part"));
    for part in all {
        let named = part_of(MUSIC, part.sha512());
        assert_eq!(
            fetch(&friend, &named, 0).await.expect("a part"),
            part.bytes()
        );
        let len = part.bytes().len() as u64;
        let half = fetch(&friend, &named, len / 2).await.expect("the rest");
        assert_eq!(half, part.bytes()[part.bytes().len() / 2..]);
        assert_eq!(fetch(&friend, &named, len).await, Ok(Vec::new()));
        let behind = fetch(&friend, &named, len + 1).await;
        assert_eq!(behind, Err(StatusCode::Invalid));
    }

    for (plugin, sha512) in [
        (MUSIC, [7; 64]),
        // The package itself is for nobody.
        (
            MUSIC,
            sha512(&plugin.pack())[..].try_into().expect("a hash"),
        ),
        ("org.example.other", *had.face.sha512()),
        ("no id", *had.face.sha512()),
        ("../../..", *had.face.sha512()),
    ] {
        let refused = fetch(&friend, &part_of(plugin, &sha512), 0).await;
        assert_eq!(refused, Err(StatusCode::NotFound), "{plugin}");
    }
    let mut two = face.header(0);
    two.attachment_id = 1;
    let mut replies = ask(&friend, &two).await;
    let refused = first(&mut replies).await.expect("no reset");
    assert!(
        matches!(&refused, download_reply::Kind::Refused(status) if status.code() == StatusCode::Invalid),
        "{refused:?}"
    );

    // A start finds the same, and mends what is not as it was.
    soon(server.server.shutdown()).await.expect("stopped");
    let folder = place(&dir).join("parts");
    let [face, assets, code] = all.map(|part| {
        names(&Parts {
            face: part.clone(),
            assets: None,
            code: None,
        })
    });
    std::fs::write(folder.join(&face[0]), b"short").expect("written");
    let mut other = had.assets.as_ref().expect("assets").bytes().to_vec();
    other[50_000] ^= 1;
    std::fs::write(folder.join(&assets[0]), other).expect("written");
    std::fs::remove_file(folder.join(&code[0])).expect("removed");
    std::fs::write(folder.join("half"), b"half").expect("written");
    let (server, owner) = started(&dir).await;
    assert_eq!(kept_parts(&dir), names(&had));
    for part in all {
        let named = part_of(MUSIC, part.sha512());
        assert_eq!(
            fetch(&owner, &named, 0).await.expect("a part"),
            part.bytes()
        );
    }
    soon(server.server.shutdown()).await.expect("stopped");

    let key = std::sync::Arc::new(wire::key(200));
    let world = wire::open_world(dir.path(), &key);
    let server = start_without_plugins(dir.path(), world, &key);
    let owner = sign_in(&server, OWNER, None).await.expect("a member");
    let named = part_of(MUSIC, had.face.sha512());
    assert_eq!(fetch(&owner, &named, 0).await, Err(StatusCode::Unsupported));
    soon(server.server.shutdown()).await.expect("stopped");
}

/// A download that has begun gets the file it was promised, whatever becomes of
/// the plugin meanwhile, and leaves nothing behind.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_update_and_a_removal_do_not_disturb_a_download_that_has_begun() {
    let dir = TempDir::new("plugin-parts-update");
    let server = start(dir.path(), test_limits());
    let mut owner = claim(&server, OWNER).await;
    let friend = friend_of(&server, &mut owner).await;
    // More than arrives while nobody reads.
    let len = 2 * UNI_STREAM_RECEIVE_WINDOW as usize;
    let mut before = whole("1.0.0", 1, len);
    install(&mut owner, &before.pack())
        .await
        .expect("installed");
    // Made before a download begins: one that nobody reads has 30 seconds.
    let next = whole("1.1.0", 2, len);
    let next = (next.pack(), names(&parts(&next)), next);
    for next in [Some(next), None] {
        let had = parts(&before);
        let assets = had.assets.as_ref().expect("assets");
        let named = part_of(MUSIC, assets.sha512());
        let mut replies = ask(&friend, &named.header(0)).await;
        let accepted = first(&mut replies).await.expect("no reset");
        assert!(matches!(accepted, download_reply::Kind::Accepted(_)));
        match &next {
            Some((package, names, _)) => {
                install(&mut owner, package).await.expect("updated");
                assert_eq!(&kept_parts(&dir), names);
                // The code is the same in both.
                let code = part_of(MUSIC, had.code.as_ref().expect("code").sha512());
                fetch(&friend, &code, 0).await.expect("still there");
            }
            None => {
                owner.ok(remove(false)).await;
                let begin = Instant::now();
                while on_disk(&dir).len() > NOTHING.len() {
                    assert!(begin.elapsed() < wire::STEP, "{:?}", on_disk(&dir));
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            }
        }
        assert!(rest(replies).await == assets.bytes(), "the whole of it");
        assert_eq!(fetch(&friend, &named, 0).await, Err(StatusCode::NotFound));
        before = next.map_or(before, |(_, _, next)| next);
    }
    soon(server.server.shutdown()).await.expect("stopped");
}

/// A package that the world refuses in the end leaves the parts of the one
/// before as they were.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_package_that_is_refused_leaves_no_parts() {
    let dir = TempDir::new("plugin-parts-refused");
    let server = start(dir.path(), test_limits());
    let mut owner = claim(&server, OWNER).await;
    let first = whole("1.0.0", 1, 1000);
    install(&mut owner, &first.pack()).await.expect("installed");
    let there = on_disk(&dir);
    // Its place is taken by what cannot be moved out of the way.
    std::fs::create_dir_all(place(&dir).join("package.old/x")).expect("made");
    let second = whole("1.1.0", 2, 1000).pack();
    let refused = install(&mut owner, &second).await.expect_err("no place");
    assert_eq!(refused.code(), StatusCode::Internal);
    std::fs::remove_dir_all(place(&dir).join("package.old")).expect("removed");
    assert_eq!(on_disk(&dir), there);
    // Its texts use what a client does not know.
    let third = music("1.2.0")
        .with_texts("name = Music\nsummary = It plays\nlabel = A setting\nsum = { NUMBER($a) }\n");
    let refused = install(&mut owner, &third.pack()).await.expect_err("no");
    assert_eq!(refused.code(), StatusCode::Invalid);
    assert!(refused.message.contains("the message sum"), "{refused:?}");
    assert_eq!(on_disk(&dir), there);
    assert_eq!(kept_parts(&dir), names(&parts(&first)));
    soon(server.server.shutdown()).await.expect("stopped");
}

/// Somebody who opens more than they may and reads none of it, and somebody
/// else: the bounds of attachments are those of parts.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn who_reads_nothing_holds_their_own_streams_and_nobody_elses() {
    let dir = TempDir::new("plugin-parts-many");
    let server = start(dir.path(), test_limits());
    let mut owner = claim(&server, OWNER).await;
    let friend = friend_of(&server, &mut owner).await;
    let plugin = whole("1.0.0", 1, 2 * UNI_STREAM_RECEIVE_WINDOW as usize);
    install(&mut owner, &plugin.pack())
        .await
        .expect("installed");
    let had = parts(&plugin);
    let assets = had.assets.as_ref().expect("assets");
    let named = part_of(MUSIC, assets.sha512());
    let mut open = Vec::new();
    for _ in 0..MAX_FILE_STREAMS {
        let mut replies = ask(&friend, &named.header(0)).await;
        let accepted = first(&mut replies).await.expect("no reset");
        assert!(matches!(accepted, download_reply::Kind::Accepted(_)));
        open.push(replies);
    }
    let mut more = ask(&friend, &named.header(0)).await;
    let refused = first(&mut more).await.expect_err("one too many");
    assert_eq!(refused, StreamResetCode::LimitExceeded);
    let whole = fetch(&owner, &named, 0).await.expect("somebody else");
    assert!(whole == assets.bytes());

    // Who lets go of one may open another.
    drop(open.pop());
    let begin = Instant::now();
    let face = part_of(MUSIC, had.face.sha512()).header(0);
    while first(&mut ask(&friend, &face).await).await.is_err() {
        assert!(begin.elapsed() < wire::STEP, "its place is never free");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    soon(server.server.shutdown()).await.expect("stopped");
}

/// The largest part is on its way to somebody and stands still, for they have
/// read the start of it alone: that holds up nothing else on the connection.
/// What goes first where all of them want to go at the same time is tried in
/// `the_chat_passes_the_largest_part` of `parties-core`.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn voice_and_chat_go_on_beside_a_part_that_nobody_reads() {
    const LARGEST: usize = 16 * MIB - 1024;
    const { assert!(LARGEST as u64 > 3 * UNI_STREAM_RECEIVE_WINDOW) };
    let dir = TempDir::new("plugin-parts-voice");
    let server = start(dir.path(), test_limits());
    let mut owner = claim(&server, OWNER).await;
    let mut friend = friend_of(&server, &mut owner).await;
    let plugin = whole("1.0.0", 1, LARGEST);
    install(&mut owner, &plugin.pack())
        .await
        .expect("installed");
    let had = parts(&plugin);
    let assets = had.assets.as_ref().expect("assets");
    let (room, general) = (owner.channel("General"), owner.channel("general"));
    owner.join_voice(room).await;
    friend.join_voice(room).await;
    let track = owner.publish(v2::TrackKind::Voice).await;

    let named = part_of(MUSIC, assets.sha512());
    let mut replies = ask(&friend, &named.header(0)).await;
    let accepted = first(&mut replies).await.expect("no reset");
    assert!(matches!(accepted, download_reply::Kind::Accepted(_)));
    for seq in 0..20 {
        spoken(&owner, &friend, track, seq).await;
    }
    let message = Body::SendMessage(v2::SendMessage {
        channel_id: general,
        text: "still here".to_owned(),
        ..v2::SendMessage::default()
    });
    owner.ok(message).await;
    let came = |event: &v2::Event| matches!(&event.body, Some(v2::event::Body::MessageCreated(_)));
    friend.event(came).await;
    // More of it is still to come than the connection could have held.
    assert!(rest(replies).await == assets.bytes());
    soon(server.server.shutdown()).await.expect("stopped");
}

/// A disk that was full at a start, or a file that another program had: once
/// that is over the members get the parts, without another start.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn parts_that_cannot_be_written_at_a_start_are_written_later() {
    let dir = TempDir::new("plugin-parts-mended");
    let server = start(dir.path(), test_limits());
    let mut owner = claim(&server, OWNER).await;
    let plugin = whole("1.0.0", 1, 1000);
    install(&mut owner, &plugin.pack())
        .await
        .expect("installed");
    let face = parts(&plugin).face;
    let named = part_of(MUSIC, face.sha512());
    let folder = place(&dir).join("parts");
    let begins = || {
        // No folder can be made where there is a file.
        std::fs::remove_dir_all(&folder).expect("removed");
        std::fs::write(&folder, b"in the way").expect("written");
        wire::start_with_plugins(dir.path(), |plugins| {
            plugins.mended_after = Duration::from_millis(50);
        })
    };
    soon(server.server.shutdown()).await.expect("stopped");
    let server = begins();
    let mut owner = sign_in(&server, OWNER, None).await.expect("a member");
    // Before its packages are read the server speaks of none.
    list(&mut owner).await;
    until_logged(&mut owner, MUSIC, "cannot write the files").await;
    let refused = fetch(&owner, &named, 0).await;
    assert_eq!(refused, Err(StatusCode::Internal));
    std::fs::remove_file(&folder).expect("removed");
    until_logged(&mut owner, MUSIC, "has written the files").await;
    let had = fetch(&owner, &named, 0).await.expect("it is there");
    assert_eq!(had, face.bytes());
    assert_eq!(kept_parts(&dir), names(&parts(&plugin)));
    let log = Body::FetchPluginLog(v2::FetchPluginLog {
        plugin_id: MUSIC.to_owned(),
    });
    let Some(Payload::FetchPluginLog(log)) = owner.ok(log).await else {
        panic!("no log");
    };
    let said = log.lines.iter().filter(|line| line.text.contains("files"));
    assert_eq!(said.count(), 2, "each once: {:?}", log.lines);
    soon(server.server.shutdown()).await.expect("stopped");

    // A plugin that is removed meanwhile leaves nothing, and nothing of it is
    // written afterwards.
    let server = begins();
    let mut owner = sign_in(&server, OWNER, None).await.expect("a member");
    // Before its packages are read the server speaks of none.
    list(&mut owner).await;
    until_logged(&mut owner, MUSIC, "cannot write the files").await;
    owner.ok(remove(false)).await;
    let begin = Instant::now();
    while on_disk(&dir).len() > NOTHING.len() {
        assert!(begin.elapsed() < wire::STEP, "{:?}", on_disk(&dir));
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    install(&mut owner, &plugin.pack())
        .await
        .expect("installed");
    assert_eq!(fetch(&owner, &named, 0).await.as_deref(), Ok(face.bytes()));
    soon(server.server.shutdown()).await.expect("stopped");
}

/// Somebody who leaves what is said on the connection unread gives a download
/// no room for even its first word, and an upload none for the word it begins
/// with. Each has as long as every chunk, 30 seconds, and then its place is free.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_transfer_without_room_for_its_first_word_ends() {
    const ROOM: u64 = 64 * 1024;
    let dir = TempDir::new("plugin-parts-room");
    let server = start(dir.path(), test_limits());
    let mut owner = claim(&server, OWNER).await;
    let plugin = whole("1.0.0", 1, 1000);
    install(&mut owner, &plugin.pack())
        .await
        .expect("installed");
    let mut config = ClientConfig::default();
    config.profile.receive_window = ROOM;
    let endpoint = ClientEndpoint::bind("127.0.0.1:0".parse().expect("an address"), config);
    let endpoint = endpoint.expect("a client socket");
    let code = code(&owner.create_code().await);
    let friend = wire::sign_in_with(endpoint, &server, server.address, 2, Some(code)).await;
    let mut friend = friend.expect("a member");
    let general = owner.channel("general");
    let upload = v2::BeginUpload {
        channel_id: general,
        name: "notes.txt".to_owned(),
        size: 5,
        media_type: "text/plain".to_owned(),
        sha512: sha512(b"notes"),
        ..v2::BeginUpload::default()
    };
    let Some(Payload::BeginUpload(upload)) = friend.ok(Body::BeginUpload(upload)).await else {
        panic!("no token");
    };
    let text = "\u{2603}".repeat(4000);
    let messages = ROOM as usize / text.len() + 1;
    let received = |friend: &Raw| friend.session.connection.stats().received_bytes;
    let before = received(&friend);
    for _ in 0..messages {
        let message = v2::SendMessage {
            channel_id: general,
            text: text.clone(),
            ..v2::SendMessage::default()
        };
        owner.ok(Body::SendMessage(message)).await;
    }
    // They take the room before a download wants some: what is left to be
    // written of them goes before every file.
    let begin = Instant::now();
    while received(&friend) < before + ROOM {
        assert!(begin.elapsed() < wire::STEP, "{}", received(&friend));
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let there = part_of(MUSIC, parts(&plugin).face.sha512()).header(0);
    let none = part_of(MUSIC, &[7; 64]).header(0);
    // It is to say how far it has got, and waits for the bytes only then.
    let (_sends, mut accepted) = open(&friend, &upload.token).await;
    let mut asked = Vec::new();
    for header in [&there, &none, &there] {
        asked.push(ask(&friend, header).await);
    }
    let accepted = tokio::time::timeout(wire::LONG, accepted.next()).await;
    let ended = accepted.expect("it ends").expect_err("it has no room");
    let reset = StreamError::Reset(StreamResetCode::Cancelled);
    assert!(
        matches!(&ended, FrameReadError::Stream(error) if *error == reset),
        "{ended:?}"
    );
    for mut replies in asked {
        let chunk = replies.stream.read_chunk(TRANSFER_CHUNK_LEN);
        let chunk = tokio::time::timeout(wire::LONG, chunk).await;
        let ended = chunk.expect("it ends");
        assert_eq!(ended, Err(StreamError::Reset(StreamResetCode::Cancelled)));
    }
    // Who reads again is served again.
    let came = |event: &v2::Event| matches!(&event.body, Some(v2::event::Body::MessageCreated(_)));
    for _ in 0..messages {
        friend.event(came).await;
    }
    let named = part_of(MUSIC, parts(&plugin).face.sha512());
    fetch(&friend, &named, 0).await.expect("the face");
    soon(server.server.shutdown()).await.expect("stopped");
}
