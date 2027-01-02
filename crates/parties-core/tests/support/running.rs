//! A page of `plugins/sketch` that runs in the client, against
//! `plugins/escape` on the real server.

// Every test binary uses a different part of this module.
#![allow(dead_code)]

use std::path::Path;
use std::sync::OnceLock;

use parties_core::plugin_page::drawing::{Element, Page, Size};
use parties_core::{
    Acted, EngineConfig, PageContext, PageSound, PluginPage, PluginPageEnd, PluginPageState,
    RunPage, RunPageError, ServerRef, SessionHandle,
};
use parties_identity::{Host, JoinCode, JoinLink};
use parties_perm::Permissions;
use parties_plugin_api::page::Action;
use parties_proto::v2::{self, ChannelKind, overwrite::Target, plugin_text::Kind};
use parties_testkit::{ImpairedRelay, TestPlugin};
use wit_component::ComponentEncoder;

use super::playing::{RUNS_WITHIN, guest, obeys, runs, sign_in, starts, that_obeys, turns_on};
use super::support::real::{RealServer, secret};
use super::support::{Client, config, soon, wait_for};

/// The component `plugins/sketch`, made as the tools of an author make it.
pub fn sketch() -> &'static [u8] {
    static BUILT: OnceLock<Vec<u8>> = OnceLock::new();
    BUILT.get_or_init(|| {
        let module = guest::building::build("sketch", "wasm32-unknown-unknown");
        ComponentEncoder::default()
            .module(&module)
            .and_then(|encoder| encoder.validate(true).encode())
            .expect("a component")
    })
}

/// The same code by another hash.
pub fn sketch_of(edition: u8) -> Vec<u8> {
    // A section for whoever wants one: its kind, its length, a name of one
    // letter, and nothing in it.
    [sketch(), &[0, 2, 1, b'a' + edition]].concat()
}

/// A second of silence, by its header; no more than that is read.
pub fn sound() -> Vec<u8> {
    let format = [
        &1_u16.to_le_bytes()[..],
        &1_u16.to_le_bytes(),
        &48_000_u32.to_le_bytes(),
        &96_000_u32.to_le_bytes(),
        &2_u16.to_le_bytes(),
        &16_u16.to_le_bytes(),
        b"data",
        &2_u32.to_le_bytes(),
        &[0; 2],
    ]
    .concat();
    let len = u32::try_from(format.len() + 12).expect("short");
    let head = [
        b"RIFF",
        &len.to_le_bytes()[..],
        b"WAVEfmt ",
        &16_u32.to_le_bytes(),
    ];
    [head.concat(), format].concat()
}

/// The plugin of the tests with a page, a picture and a sound.
pub fn plugin(version: &str, page: Vec<u8>, picture: u64) -> TestPlugin {
    that_obeys(version, "")
        .with_picture("ace.png", 100_000, picture)
        .with_file("assets/deal.wav", sound())
        .with_page(page)
}

/// Two members in a channel in which an activity of the plugin runs.
pub struct Party {
    pub server: RealServer,
    pub owner: SessionHandle,
    pub member: SessionHandle,
    pub channel: u64,
    pub activity: u64,
    pub clients: [Client; 2],
    /// Between the member and the server.
    pub relay: ImpairedRelay,
}

impl Party {
    pub async fn new(seed: u8) -> Self {
        Self::with(seed, &plugin("1.0.0", sketch().to_vec(), 1), config()).await
    }

    /// With this plugin, and the clients set up so.
    pub async fn with(seed: u8, plugin: &TestPlugin, config: EngineConfig) -> Self {
        let server = RealServer::start(seed);
        let clients = [1, 2].map(|one| Client::with_config(seed + one, config.clone()));
        let link = ServerRef::link(&server.link(None)).expect("a link");
        let owner = sign_in(&clients[0], link.with_join_code(server.owner_code())).await;
        let code = join_code(&owner).await;
        let relay = ImpairedRelay::start(server.address, u64::from(seed));
        let relay = relay.expect("a relay on loopback");
        let front = relay.front_addr();
        let host = Host::from_ip(front.ip()).expect("an address of one host");
        let link = JoinLink::new(host, front.port(), None, server.key.public_key());
        let link = ServerRef::link(&link.expect("a port above zero")).expect("a link");
        let member = sign_in(&clients[1], link.with_join_code(code)).await;
        let channel = owner.state().channels_of(ChannelKind::Text)[0].id;
        installs(&owner, plugin).await;
        turns_on(&owner, &mut owner.reader(), channel).await;
        let mut party = Self {
            server,
            owner,
            member,
            channel,
            activity: 0,
            clients,
            relay,
        };
        party.activity = party.starts().await;
        party
    }

    /// One more activity, once both know of it.
    pub async fn starts(&self) -> u64 {
        let activity = starts(&self.owner, self.channel).await;
        for one in [&self.owner, &self.member] {
            let knows =
                |state: &parties_core::SessionState| state.plugins.activities.contains(activity);
            wait_for(&mut one.reader(), knows).await;
        }
        activity
    }

    /// Has the plugin do something.
    pub async fn orders(&self, order: &str) {
        let done = obeys(&self.owner, self.channel, order).await;
        assert_eq!(done.expect("it answers"), "ok", "{order}");
    }

    /// Has the pages of this activity do something.
    pub async fn tells(&self, activity: u64, what: &str) {
        self.orders(&format!("party send-all {activity} {what}"))
            .await;
    }

    pub async fn updates(&self, plugin: &TestPlugin, version: &str) {
        installs(&self.owner, plugin).await;
        runs(&mut self.owner.reader(), version).await;
    }

    /// Takes from the member what this permission is for.
    pub async fn denies(&self, denied: Permissions) {
        let state = self.owner.state();
        let channel = state.channels.get(self.channel).expect("the channel");
        let set = v2::SetOverwrite {
            channel_id: self.channel,
            base_revision: channel.revision,
            overwrite: Some(v2::Overwrite {
                allow: 0,
                deny: denied.bits(),
                target: Some(Target::UserId(self.member.state().user_id)),
            }),
        };
        soon(self.owner.request(set)).await.expect("set");
    }
}

pub async fn join_code(owner: &SessionHandle) -> JoinCode {
    let created = soon(owner.request(v2::CreateJoinCode::default())).await;
    secret(&created.expect("a join code").code)
}

pub async fn installs(owner: &SessionHandle, plugin: &TestPlugin) {
    // The server checks and writes all of it before it answers.
    let installed = owner.install_plugin(plugin.pack().into());
    let installed = tokio::time::timeout(RUNS_WITHIN, installed).await;
    installed.expect("it answers").expect("installed");
}

pub fn context() -> PageContext {
    PageContext {
        place: Size {
            width: 800.0,
            height: 600.0,
        },
        touch: false,
        dark: true,
        still: false,
        seen: true,
        language: "en".to_owned(),
    }
}

/// The same where the window shows something else.
pub fn unseen() -> PageContext {
    PageContext {
        seen: false,
        ..context()
    }
}

pub fn wanted(activity_id: u64) -> RunPage {
    RunPage {
        activity_id,
        context: context(),
        all_the_same: None,
        only: None,
    }
}

/// Whoever draws a page: what they have of it, from what was given out alone.
pub struct Drawer {
    pub page: PluginPage,
    pub drawn: Page,
    pub states: Vec<PluginPageState>,
    pub pictures: Vec<String>,
    pub sounds: Vec<PageSound>,
    /// How often the members were others.
    pub members: usize,
    /// How often the pictures of the package were others.
    pub packed: usize,
}

impl Drawer {
    pub fn new(member: &SessionHandle, activity: u64) -> Self {
        Self::of(member.run_page(wanted(activity))).expect("a page")
    }

    pub fn of(page: Result<PluginPage, RunPageError>) -> Result<Self, RunPageError> {
        Ok(Self {
            page: page?,
            drawn: Page::default(),
            states: Vec::new(),
            pictures: Vec::new(),
            sounds: Vec::new(),
            members: 0,
            packed: 0,
        })
    }

    /// One that is open.
    pub async fn opens(member: &SessionHandle, activity: u64) -> Self {
        let mut drawer = Self::new(member, activity);
        drawer.is_open().await;
        drawer
    }

    /// Takes what is new. `false` once it is over and that was said.
    pub async fn takes(&mut self) -> bool {
        let Some(news) = self.page.next().await else {
            return false;
        };
        if let Some(difference) = news.page {
            assert!(!difference.is_empty());
            self.drawn = self.drawn.apply(difference).expect("it is of this page");
            assert_eq!(&self.drawn, &**self.page.page());
        }
        self.states.extend(news.state);
        self.pictures.extend(news.pictures);
        self.sounds.extend(news.sounds);
        self.members += usize::from(news.members);
        self.packed += usize::from(news.packed);
        true
    }

    /// Takes what is new until it is so.
    pub async fn until(&mut self, what: &str, is_so: impl Fn(&Self) -> bool) {
        let waits = async {
            while !is_so(self) {
                assert!(self.takes().await, "{what}: over, {:?}", self.states);
            }
        };
        if tokio::time::timeout(2 * RUNS_WITHIN, waits).await.is_err() {
            panic!("{what}: {:?} with {:?}", self.states, self.texts());
        }
    }

    pub fn state(&self) -> Option<&PluginPageState> {
        self.states.last()
    }

    pub async fn is_open(&mut self) {
        self.until("it opens", |page| {
            page.state() == Some(&PluginPageState::Open)
        })
        .await;
    }

    /// How it ends. Nothing is left of it then, and nothing more is said.
    pub async fn ends(&mut self) -> PluginPageEnd {
        let is_over = |page: &Self| matches!(page.state(), Some(PluginPageState::Over(_)));
        self.until("it ends", is_over).await;
        assert_eq!(soon(self.page.next()).await, None);
        assert_eq!(
            self.page.act(Action::Pressed("press".to_owned())),
            Acted::Refused
        );
        assert_eq!(self.page.members().len(), 0);
        match self.page.state() {
            PluginPageState::Over(end) => end,
            other => panic!("it is over, and not {other:?}"),
        }
    }

    pub fn texts(&self) -> Vec<&str> {
        let nodes = self.drawn.nodes().iter();
        nodes.filter_map(|node| text(&node.element)).collect()
    }

    pub async fn shows(&mut self, text: &str) {
        self.until(text, |page| page.texts().contains(&text)).await;
    }

    /// Presses the button with this key.
    pub fn presses(&self, key: &str) -> Acted {
        self.page.act(Action::Pressed(key.to_owned()))
    }
}

fn text(element: &Element) -> Option<&str> {
    match element.text()?.kind.as_ref()? {
        Kind::Plain(text) => Some(text),
        Kind::Message(_) => None,
    }
}

/// How many notes there are in this folder, without one that is only begun.
pub fn notes_in(folder: &Path) -> usize {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    entries
        .filter(|entry| entry.path().extension() == Some("note".as_ref()))
        .count()
}
