//! A server that a test answers for, whose plugin has pages that run
//! (`plugins/sketch`): it gives the parts of every version to whoever asks for
//! them, and the pages are for the test.

// Every test binary uses a different part of this module.
#![allow(dead_code)]

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use parties_core::{EngineConfig, SessionHandle};
use parties_plugin_api::Package;
use parties_proto::bytes::Bytes;
use parties_proto::limits::{PAGE_FRAME_OVERHEAD, PAGE_PICTURE_PART_LEN, PAGE_PICTURE_WINDOW};
use parties_proto::stream::StreamType;
use parties_proto::v2::page_client_frame::Kind as FromPage;
use parties_proto::v2::page_server_frame::Kind as ToPage;
use parties_proto::v2::{self, PagePicture, Plugin, Ready, event};
use parties_testkit::TestPlugin;
use parties_transport::{Connection, ServerConfig};
use tokio::sync::mpsc;

use super::page_server::{ACTIVITY, MUSIC, START, Side, playing};
use super::parts_server::{Fetch, part};
use super::running::{Drawer, sketch, sound};
use super::support::{Client, Peer, TestServer, soon, wait_for};

/// What the server has, by the hash it is asked for.
type Files = Arc<Mutex<BTreeMap<Bytes, Bytes>>>;

/// What was asked for, and when.
type Asks = Arc<Mutex<Vec<(Bytes, Instant)>>>;

/// This version of the plugin: its page, a picture of its own and a sound.
pub fn edition(turn: u64) -> TestPlugin {
    without_page(turn).with_page(sketch().to_vec())
}

pub fn without_page(turn: u64) -> TestPlugin {
    TestPlugin::new(MUSIC, &format!("1.0.{turn}"))
        .with_picture("ace.png", 10_000, turn)
        .with_file("assets/deal.wav", sound())
}

pub struct Stage {
    pub client: Client,
    pub peer: Peer,
    pub member: SessionHandle,
    files: Files,
    asks: Asks,
    sides: mpsc::UnboundedReceiver<Side>,
    _server: TestServer,
}

impl Stage {
    /// The first version of the plugin runs, and so does its activity.
    pub async fn new(seed: u8, config: EngineConfig) -> Self {
        let (files, asks) = (Files::default(), Asks::default());
        let ready = Ready {
            plugins: vec![puts(&files, &edition(0))],
            ..playing()
        };
        let mut server = TestServer::start_with(seed, ready, ServerConfig::default());
        let client = Client::with_config(seed, config);
        let session = client.join(&server).await;
        let peer = server.peer().await;
        let (tells, sides) = mpsc::unbounded_channel();
        let has = (Arc::clone(&files), Arc::clone(&asks));
        tokio::spawn(serves(peer.connection.clone(), has, tells));
        Self {
            member: client.engine.session(session).expect("the session"),
            client,
            peer,
            files,
            asks,
            sides,
            _server: server,
        }
    }

    /// The plugins are these now, as an update makes them, and the client has
    /// heard of it.
    pub async fn updates(&mut self, plugin: &TestPlugin) {
        let plugin = puts(&self.files, plugin);
        let changed = v2::PluginChanged {
            plugin: Some(plugin.clone()),
        };
        self.peer.event(event::Body::PluginChanged(changed)).await;
        wait_for(&mut self.member.reader(), |state| {
            let running = state.plugins.running.get(&plugin.id);
            running.is_some_and(|running| **running == plugin)
        })
        .await;
    }

    /// The server does not find the code of the plugin for now. Gives back what
    /// has it there again.
    pub fn loses_the_code(&self) -> impl FnOnce() + use<> {
        let state = self.member.state();
        let code = state.plugins.running[MUSIC].code.as_ref().expect("code");
        let (name, files) = (code.sha512.clone(), Arc::clone(&self.files));
        let code = files.lock().expect("nobody failed").remove(&name);
        let code = code.expect("it was there");
        move || {
            files.lock().expect("nobody failed").insert(name, code);
        }
    }

    /// When the code of the plugin was asked for.
    pub fn code_asked(&self) -> Vec<Instant> {
        let state = self.member.state();
        let code = state.plugins.running[MUSIC].code.as_ref().expect("code");
        let asks = self.asks.lock().expect("nobody failed");
        let of_code = asks.iter().filter(|(name, _)| *name == code.sha512);
        of_code.map(|(_, at)| *at).collect()
    }

    /// The next page the client asks for, which the plugin takes.
    pub async fn takes(&mut self) -> Side {
        let mut side = soon(self.sides.recv()).await.expect("the server is there");
        side.time(START).await;
        side
    }

    /// Opens a page, and waits until it is open.
    pub async fn opens(&mut self) -> (Drawer, Side) {
        let mut page = Drawer::new(&self.member, ACTIVITY);
        let side = self.takes().await;
        page.is_open().await;
        (page, side)
    }
}

/// Has the server give the parts of this plugin, which it names so.
fn puts(files: &Files, plugin: &TestPlugin) -> Plugin {
    let package = Package::read(&plugin.pack()).expect("a package");
    let (named, parts) = (&package.manifest().face.plugin, package.parts());
    let puts = |bytes: &[u8]| {
        let named = part(bytes);
        let mut files = files.lock().expect("nobody failed");
        files.insert(named.sha512.clone(), Bytes::copy_from_slice(bytes));
        named
    };
    Plugin {
        id: named.id.to_string(),
        version: named.version.to_string(),
        face: Some(puts(parts.face.bytes())),
        assets: parts.assets.as_ref().map(|part| puts(part.bytes())),
        code: parts.code.as_ref().map(|part| puts(part.bytes())),
        ..Plugin::default()
    }
}

async fn serves(
    connection: Connection,
    (files, asks): (Files, Asks),
    pages: mpsc::UnboundedSender<Side>,
) {
    while let Ok(incoming) = connection.accept_stream().await {
        let Ok((kind, send, recv)) = incoming.accept().await else {
            return;
        };
        if kind == StreamType::Plugin {
            if pages.send(Side::of(send, recv).await).is_err() {
                return;
            }
            continue;
        }
        assert_eq!(kind, StreamType::Download);
        let fetch = Fetch::of(send, recv).await;
        let asked = (fetch.sha512.clone(), Instant::now());
        asks.lock().expect("nobody failed").push(asked);
        let file = files.lock().expect("nobody failed");
        let file = file.get(&fetch.sha512).cloned();
        tokio::spawn(async move {
            match file {
                Some(file) => fetch.gives(&file).await,
                None => fetch.refuses().await,
            }
        });
    }
}

/// Has the page do this. It is one message of it.
pub async fn tells(side: &mut Side, what: &str) {
    let what = Bytes::copy_from_slice(what.as_bytes());
    assert!(side.sends(Some(ToPage::Message(what))).await);
}

/// Gives every picture this page asks for, so many bytes of each, until the
/// connection is gone. It says which it gives.
pub fn gives_pictures(side: Side, len: usize) -> mpsc::UnboundedReceiver<String> {
    let (says, gives) = mpsc::unbounded_channel();
    let mut desk = Desk {
        side,
        len,
        asked: VecDeque::new(),
        room: ROOM,
    };
    tokio::spawn(async move {
        while let Some(name) = desk.next().await {
            let _ = says.send(name.clone());
            if desk.gives(&name).await.is_none() {
                return;
            }
        }
    });
    gives
}

/// What may be on its way of pictures, and room for what the page took of
/// messages, which it says together.
const ROOM: usize = PAGE_PICTURE_WINDOW - PAGE_PICTURE_PART_LEN;

struct Desk {
    side: Side,
    len: usize,
    asked: VecDeque<String>,
    room: usize,
}

impl Desk {
    async fn next(&mut self) -> Option<String> {
        while self.asked.is_empty() {
            self.hears().await?;
        }
        self.asked.pop_front()
    }

    async fn hears(&mut self) -> Option<()> {
        let frame = self.side.reader.next().await.ok()??;
        match frame.kind {
            Some(FromPage::Picture(name)) => self.asked.push_back(name),
            Some(FromPage::Taken(taken)) => {
                let taken = usize::try_from(taken).expect("short");
                self.room = ROOM.min(self.room + taken);
            }
            _ => {}
        }
        Some(())
    }

    async fn gives(&mut self, name: &str) -> Option<()> {
        let mut left = self.len;
        while left > 0 {
            let now = left.min(PAGE_PICTURE_PART_LEN);
            while self.room < now + PAGE_FRAME_OVERHEAD {
                self.hears().await?;
            }
            self.room -= now + PAGE_FRAME_OVERHEAD;
            let mut picture = PagePicture {
                data: vec![7; now].into(),
                ..PagePicture::default()
            };
            if left == self.len {
                name.clone_into(&mut picture.name);
                picture.len = u32::try_from(left).expect("short");
            }
            let is_sent = self.side.sends(Some(ToPage::Picture(picture))).await;
            is_sent.then_some(())?;
            left -= now;
        }
        Some(())
    }
}
