//! A voice room of the real server with a plugin that is on in it, its owner Mila in
//! a window there, and whoever joins her.

use core::time::Duration;

use parties_core::{EngineConfig, SessionHandle};
use parties_identity::JoinLink;
use parties_perm::Permissions;
use parties_proto::v2::{self, ChannelKind, overwrite};
use parties_testkit::TestPlugin;
use parties_testkit::relay::{ImpairedRelay, LinkImpairment};
use parties_ui::Command;
use parties_ui::model::{ActivityLine, RoomId, ShellState};

use super::plugins::{install_package, listed, member, owner};
use super::real::RealServer;
use super::relay::through;
use super::video::{host, join};
use super::{Live, Setup, config, soon};

pub const POKER: &str = "org.example.poker";

/// Nothing arrives.
pub const CUT: LinkImpairment = LinkImpairment {
    loss: 1.0,
    ..LinkImpairment::NONE
};

/// A server with a plugin that is on everywhere, and its owner in the voice
/// room.
pub struct Table {
    pub server: RealServer,
    pub mila: Live,
    pub owner: SessionHandle,
    /// What the plugin is called everywhere.
    pub plugin: String,
    /// The voice room, and the text channel the plugin takes orders in.
    pub room: RoomId,
    pub text: u64,
}

impl Table {
    pub async fn start(seed: u8, plugin: &TestPlugin) -> Self {
        Self::with_package(seed, POKER, plugin.pack()).await
    }

    /// The same with the plugin of this name, as the file of its package has it.
    pub async fn with_package(seed: u8, plugin: &str, package: Vec<u8>) -> Self {
        let server = RealServer::start(seed);
        let (mila, owner) = owner(&server, seed + 1).await;
        install_package(&owner, package).await;
        let approve = listed(&owner).await[0].approval();
        soon(owner.request(approve)).await.expect("approved");
        let state = owner.state();
        let of = |kind: ChannelKind| {
            let mut channels = state.channels.values();
            let channel = channels.find(|channel| channel.kind() == kind);
            channel.expect("a new party has one").id
        };
        let (room, text) = (of(ChannelKind::Voice), of(ChannelKind::Text));
        let table = Self {
            server,
            mila,
            owner,
            plugin: plugin.to_owned(),
            room: RoomId(room),
            text,
        };
        table.works_in(&[room, text]).await;
        let enable = v2::EnablePlugin {
            plugin_id: table.plugin.clone(),
            enabled: true,
        };
        soon(table.owner.request(enable)).await.expect("turned on");
        table.sits_down(&table.mila).await;
        table
    }

    /// The same with a member who holds `permissions` by a role of their own.
    pub async fn with_jonas(seed: u8, plugin: &TestPlugin) -> (Self, Live, u64) {
        let table = Self::start(seed, plugin).await;
        let (jonas, role) = table.jonas(seed + 2).await;
        (table, jonas, role)
    }

    /// Jonas in the voice room, with a role of his own that allows nothing.
    pub async fn jonas(&self, seed: u8) -> (Live, u64) {
        let none = Permissions::EMPTY;
        let (jonas, role) = member(&self.server, &self.owner, seed, none).await;
        self.sits_down(&jonas).await;
        (jonas, role)
    }

    /// Goes into the voice room, and waits until it offers the plugin.
    pub async fn sits_down(&self, live: &Live) {
        goes_into(live, self.room).await;
        live.until("what the room offers", |state| state.activities.offered)
            .await;
    }

    /// The plugin works in these channels from now on, and in no other.
    pub async fn works_in(&self, channels: &[u64]) {
        let on = v2::SetPluginChannels {
            plugin_id: self.plugin.clone(),
            channel_ids: channels.to_vec(),
        };
        soon(self.owner.request(on)).await.expect("on there");
    }

    pub async fn obeys(&self, order: &str) {
        let run = v2::RunCommand {
            plugin_id: self.plugin.clone(),
            channel_id: self.text,
            name: "obey".to_owned(),
            arguments: order.to_owned(),
        };
        soon(self.owner.request(run)).await.expect("it answers");
    }

    /// The server part of the plugin breaks off, and the server starts it anew.
    pub async fn fails(&self) {
        let run = v2::RunCommand {
            plugin_id: self.plugin.clone(),
            channel_id: self.text,
            name: "obey".to_owned(),
            arguments: "trap".to_owned(),
        };
        // Nobody is left to answer.
        let _ = soon(self.owner.request(run)).await;
    }

    /// Jonas behind a relay, with a connection that is given up soon.
    pub async fn jonas_behind_a_relay(&self, seed: u8) -> (ImpairedRelay, Live) {
        self.behind_a_relay(seed, config()).await
    }

    /// The same with an engine that is set up like this otherwise.
    pub async fn behind_a_relay(
        &self,
        seed: u8,
        mut config: EngineConfig,
    ) -> (ImpairedRelay, Live) {
        let relay = ImpairedRelay::start(self.server.address, u64::from(seed)).expect("a relay");
        let code = soon(self.owner.request(v2::CreateJoinCode::default())).await;
        let code = JoinLink::parse_code(&code.expect("a join code").code).expect("a whole code");
        let link = self.server.code_with(code.join_code().cloned());
        let link = through(&link, &relay);
        config.transport.profile.idle_timeout = Duration::from_secs(2);
        config.transport.keep_alive_interval = Duration::from_millis(500);
        let jonas = Live::with(Setup {
            identity: Some(seed),
            name: "Jonas",
            video: Some(host()),
            config,
            ..Setup::default()
        })
        .await;
        join(&jonas, &JoinLink::parse(&link).expect("a link")).await;
        self.sits_down(&jonas).await;
        (relay, jonas)
    }

    pub async fn stop(self, jonas: Live) {
        self.mila.core.stop().await;
        jonas.core.stop().await;
        self.server.shutdown().await;
    }
}

pub async fn goes_into(live: &Live, room: RoomId) {
    live.dispatch(Command::JoinRoom(room));
    live.dispatch(Command::ShowRoom);
    live.until("the room the user is in", |state| {
        state.me.room.as_ref().is_some_and(|own| own.id == room)
    })
    .await;
}

/// What runs in the rooms of the party, in the order of the list.
pub fn lines(state: &ShellState) -> Vec<&ActivityLine> {
    let rooms = state.activities.rooms.iter();
    rooms.flat_map(|room| &room.lines).collect()
}

/// Gives a role a right in a channel, or takes it.
pub async fn has_right(table: &Table, role: u64, channel_id: u64, right: Permissions, has: bool) {
    let right = right.bits();
    let channels = &table.owner.state().channels;
    let overwrite = v2::SetOverwrite {
        channel_id,
        base_revision: channels.get(channel_id).expect("the channel").revision,
        overwrite: Some(v2::Overwrite {
            target: Some(overwrite::Target::RoleId(role)),
            allow: if has { right } else { 0 },
            deny: if has { 0 } else { right },
        }),
    };
    soon(table.owner.request(overwrite)).await.expect("set");
}
