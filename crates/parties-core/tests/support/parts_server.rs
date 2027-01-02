//! A server that a test answers for, and whose plugins have parts.

// Every test binary uses a different part of this module.
#![allow(dead_code)]

use core::time::Duration;
use std::path::Path;

use parties_core::limits::PART_TIME;
use parties_core::{
    EngineConfig, PartError, PartRequest, PluginAssets, SessionHandle, SessionState,
};
use parties_plugin_api::Package;
use parties_proto::bytes::{Bytes, BytesMut};
use parties_proto::codes::CloseCode;
use parties_proto::frame::FrameCodec;
use parties_proto::stream::StreamType;
use parties_proto::v2::{self, Plugin, PluginPart, Ready, StatusCode, download_reply, event};
use parties_testkit::TestPlugin;
use parties_transport::{
    Connection, FrameReader, RecvStream, SendStream, ServerConfig, StreamError,
};
use sha2::{Digest, Sha512};

use super::support::real::TempDir;
use super::support::{Client, Peer, TestServer, config, snapshot, soon, wait_for};

pub const CARDS: &str = "org.example.cards";

/// How many files of parts there are, whole or not.
pub fn files_in(folder: &Path) -> usize {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    entries
        .map(|entry| match entry.path() {
            path if path.is_dir() => files_in(&path),
            path => usize::from(path.file_name() != Some("key-check".as_ref())),
        })
        .sum()
}

pub fn part(bytes: &[u8]) -> PluginPart {
    PluginPart {
        size: bytes.len() as u64,
        sha512: Sha512::digest(bytes).to_vec().into(),
    }
}

/// The parts of a plugin, each as it is on the wire.
pub struct Parts {
    pub face: Bytes,
    pub assets: Bytes,
}

impl Parts {
    pub fn of(id: &str) -> Self {
        let package = TestPlugin::new(id, "1.0.0").with_picture("ace.png", 200_000, 1);
        Self::in_package(&Package::read(&package.pack()).expect("a package"))
    }

    pub fn in_package(package: &Package) -> Self {
        let parts = package.parts();
        let assets = parts.assets.as_ref().expect("a picture");
        Self {
            face: Bytes::copy_from_slice(parts.face.bytes()),
            assets: Bytes::copy_from_slice(assets.bytes()),
        }
    }

    pub fn plugin(&self, id: &str) -> Plugin {
        Plugin {
            id: id.to_owned(),
            version: "1.0.0".to_owned(),
            face: Some(part(&self.face)),
            assets: Some(part(&self.assets)),
            ..Plugin::default()
        }
    }
}

/// A download the client asked for.
pub struct Fetch {
    pub plugin: String,
    pub sha512: Bytes,
    pub send: SendStream,
    _asked: FrameReader<v2::DownloadHeader>,
}

impl Fetch {
    pub async fn next(peer: &Peer) -> Self {
        let next = soon(Self::on(&peer.connection)).await;
        next.expect("the connection is good")
    }

    /// The next there is, however long it takes; `None` once the connection has
    /// ended.
    pub async fn on(connection: &Connection) -> Option<Self> {
        let incoming = connection.accept_stream().await.ok()?;
        let (kind, send, recv): (_, _, RecvStream) =
            soon(incoming.accept()).await.expect("a stream with a type");
        assert_eq!(kind, StreamType::Download);
        Some(Self::of(send, recv).await)
    }

    /// The download that was asked for on this stream.
    pub async fn of(send: SendStream, recv: RecvStream) -> Self {
        let mut asked = FrameReader::<v2::DownloadHeader>::new(recv, FrameCodec::TRANSFER);
        let header = soon(asked.next())
            .await
            .expect("a header")
            .expect("a header");
        assert_eq!((header.attachment_id, header.offset), (0, 0));
        let part = header.plugin_part.expect("a part of a plugin");
        Self {
            plugin: part.plugin_id,
            sha512: part.sha512,
            send,
            _asked: asked,
        }
    }

    pub async fn says(&mut self, reply: impl Into<v2::DownloadReply>) {
        self.tells(reply).await.expect("sent");
    }

    async fn tells(&mut self, reply: impl Into<v2::DownloadReply>) -> Result<(), StreamError> {
        let mut frame = BytesMut::new();
        let encoded = FrameCodec::TRANSFER.encode(&reply.into(), &mut frame);
        encoded.expect("a reply fits");
        self.send.write_all(&frame).await
    }

    fn accepted(&self, size: usize) -> v2::DownloadAccepted {
        v2::DownloadAccepted {
            size: size as u64,
            offset: 0,
            sha512: self.sha512.clone(),
        }
    }

    pub async fn accepts(&mut self, size: usize) {
        self.says(self.accepted(size)).await;
    }

    /// Whatever is asked for, these are the bytes.
    pub async fn gives(mut self, bytes: &[u8]) {
        // Who has heard enough, or wants another version by now, stops the stream.
        let _ = self.tells(self.accepted(bytes.len())).await;
        let _ = self.send.write_all(bytes).await;
        let _ = self.send.finish();
    }

    /// The server does not have it.
    pub async fn refuses(mut self) {
        let refused = v2::DownloadReply {
            kind: Some(download_reply::Kind::Refused(v2::Status {
                code: StatusCode::NotFound.into(),
                ..v2::Status::default()
            })),
        };
        // Who does not want it any more has stopped the stream.
        let _ = self.tells(refused).await;
        let _ = self.send.finish();
    }

    /// Sends byte after byte until the client stops it, and says with what.
    pub async fn until_stopped(mut self) -> StreamError {
        let endless = async {
            loop {
                if let Err(error) = self.send.write_all(&[0]).await {
                    return error;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        };
        soon(endless).await
    }
}

pub struct Stage {
    pub server: TestServer,
    pub client: Client,
    pub peer: Peer,
    pub member: SessionHandle,
    pub parts: Parts,
    pub folder: TempDir,
}

impl Stage {
    /// A server with one plugin. The client has its face when it sent the right
    /// one, which is for the test.
    pub async fn new(seed: u8, change: impl FnOnce(&mut Plugin)) -> Self {
        let parts = Parts::of(CARDS);
        let mut plugin = parts.plugin(CARDS);
        change(&mut plugin);
        Self::with(seed, parts, vec![plugin], PART_TIME).await
    }

    pub async fn with(seed: u8, parts: Parts, plugins: Vec<Plugin>, patience: Duration) -> Self {
        let folder = TempDir::new("parts");
        let client = Client::with_config(
            seed,
            EngineConfig {
                picture_cache: Some(folder.path().to_owned()),
                part_timeout: patience,
                ..config()
            },
        );
        Self::of(seed, parts, plugins, client, folder).await
    }

    /// The same with a client of the test, which may keep nothing on the disk.
    pub async fn of(
        seed: u8,
        parts: Parts,
        plugins: Vec<Plugin>,
        client: Client,
        folder: TempDir,
    ) -> Self {
        let ready = Ready {
            plugins,
            picture_cache_key: vec![5; 32].into(),
            ..snapshot("Night Shift")
        };
        let mut server = TestServer::start_with(seed, ready, ServerConfig::default());
        let session = client.join(&server).await;
        let peer = server.peer().await;
        let member = client.engine.session(session).expect("the session");
        Self {
            server,
            client,
            peer,
            member,
            parts,
            folder,
        }
    }

    /// The same, after the client got the face.
    pub async fn with_face(seed: u8, change: impl FnOnce(&mut Plugin)) -> Self {
        let stage = Self::new(seed, change).await;
        Fetch::next(&stage.peer)
            .await
            .gives(&stage.parts.face)
            .await;
        stage.has_faces(1).await;
        stage
    }

    pub async fn has_faces(&self, count: usize) {
        let mut reader = self.member.reader();
        wait_for(&mut reader, |state| state.plugins.faces.len() == count).await;
    }

    pub async fn asks(&self) -> PartRequest<PluginAssets> {
        soon(self.member.plugin_assets(CARDS))
            .await
            .expect("it has some")
    }

    /// What was sent is refused with this, is not kept, and is not asked for
    /// again by whoever asks right after it.
    pub async fn refuses(&mut self, asked: &mut PartRequest<PluginAssets>, error: &PartError) {
        assert_eq!(&soon(asked.ready()).await.expect_err("it is wrong"), error);
        self.has_not(error).await;
        // The face alone, if there is one.
        let faces = self.member.state().plugins.faces.len();
        let kept = self.client.engine.picture_cache().usage();
        assert_eq!(kept.expect("it keeps files").plugins.files, faces);
        assert_eq!(files_in(self.folder.path()), faces);
    }

    pub async fn has_not(&mut self, error: &PartError) {
        let again = soon(self.member.plugin_assets(CARDS)).await;
        assert_eq!(&again.expect_err("it is known to be wrong"), error);
        self.is_well().await;
    }

    /// The plugin is another now, as an update makes it, and the client has heard
    /// of it.
    pub async fn names(&mut self, plugin: Plugin) {
        let changed = v2::PluginChanged {
            plugin: Some(plugin.clone()),
        };
        self.peer.event(event::Body::PluginChanged(changed)).await;
        self.has_named(&plugin).await;
    }

    pub async fn has_named(&self, plugin: &Plugin) {
        let mut reader = self.member.reader();
        let is_named = |state: &SessionState| {
            let running = state.plugins.running.get(&plugin.id);
            running.is_some_and(|running| **running == *plugin)
        };
        wait_for(&mut reader, is_named).await;
    }

    /// A request goes to the server and back.
    pub async fn is_well(&mut self) {
        let member = self.member.clone();
        let asked = tokio::spawn(async move { member.request(v2::DeleteChannel::default()).await });
        let request = self.peer.request().await;
        self.peer.ok(request.request_id, None).await;
        // What the answer holds is not the point.
        drop(soon(asked).await.expect("the request ends"));
    }

    pub async fn reconnects(&mut self) {
        self.peer.close(CloseCode::ServerShutdown);
        self.peer = self.server.peer().await;
    }
}
