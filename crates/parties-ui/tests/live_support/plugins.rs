//! A party with plugins on the real server, and the page about them in the
//! window of its owner.

use parties_core::{ServerRef, SessionHandle};
use parties_identity::JoinLink;
use parties_perm::Permissions;
use parties_proto::plugins::ListedPlugin;
use parties_proto::v2;
use parties_testkit::TestPlugin;
use parties_ui::Command;
use parties_ui::commands::PluginCommand;
use parties_ui::live::LiveOptions;
use parties_ui::model::{
    PartyPlugins, PartySettingsPage, PluginApproval, PluginDetail, PluginDialog, PluginHead,
    PluginsState, Press, Prompt, ShellState, View,
};

use super::real::RealServer;
use super::{Live, Setup, soon, video};

pub const MUSIC: &str = "org.example.music";

/// The owner of a new server, in the window and past it.
pub async fn owner(server: &RealServer, seed: u8) -> (Live, SessionHandle) {
    let link = server.code_with(server.claim.clone());
    owner_by(&link, seed, LiveOptions::default()).await
}

/// The same by way of `link`, with what the shell of the window does.
pub async fn owner_by(link: &JoinLink, seed: u8, options: LiveOptions) -> (Live, SessionHandle) {
    let code = ServerRef::link(link).expect("a join code");
    let live = Live::with(Setup {
        identity: Some(seed),
        joined: Some(code.with_display_name("Mila")),
        video: Some(video::host()),
        options,
        ..Setup::default()
    })
    .await;
    let session = live.session.clone().expect("it joined");
    let state = live
        .until("the party", |state| state.switcher.parties.len() == 1)
        .await;
    live.dispatch(Command::ShowView(View::Party(state.switcher.parties[0].id)));
    live.until("the party it owns", |state| state.party.owned)
        .await;
    (live, session)
}

/// Somebody who may do this in the party as well, in a window of their own.
pub async fn member(
    server: &RealServer,
    owner: &SessionHandle,
    seed: u8,
    permissions: Permissions,
) -> (Live, u64) {
    let role = v2::CreateRole {
        name: "Managers".to_owned(),
        permissions: permissions.bits(),
        ..v2::CreateRole::default()
    };
    let role = soon(owner.request(role)).await.expect("a role").id;
    let code = v2::CreateJoinCode {
        role_ids: vec![role],
        ..v2::CreateJoinCode::default()
    };
    let code = soon(owner.request(code)).await.expect("a join code");
    let secret = parties_identity::JoinLink::parse_code(&code.code).expect("a whole code");
    let link = server.code_with(secret.join_code().cloned());
    let live = video::client(seed, "Jonas").await;
    video::join(&live, &link).await;
    (live, role)
}

/// Installs a plugin, or updates it, as its owner does from another place.
pub async fn install(owner: &SessionHandle, plugin: &TestPlugin) {
    install_package(owner, plugin.pack()).await;
}

/// The same with the file of a finished package.
pub async fn install_package(owner: &SessionHandle, package: Vec<u8>) {
    let installed = soon(owner.install_plugin(package.into())).await;
    installed.expect("installed");
}

/// The plugins as the party has them.
pub async fn listed(by: &SessionHandle) -> Vec<ListedPlugin> {
    soon(by.list_plugins("en")).await.expect("a list").plugins
}

pub fn page(state: &ShellState) -> &PartyPlugins {
    &state.party_admin.plugins
}

/// The plugin that was chosen.
pub fn chosen(state: &ShellState) -> &PluginDetail {
    page(state).chosen.as_ref().expect("a plugin is chosen")
}

pub fn head(state: &ShellState) -> Option<&PluginHead> {
    page(state).chosen.as_ref().map(|chosen| &chosen.head)
}

/// What the page would approve, once it can.
pub fn approval(state: &ShellState) -> Option<&PluginApproval> {
    match head(state)? {
        PluginHead::Approve {
            approval,
            press: Press::Acts,
            ..
        } => Some(approval),
        _ => None,
    }
}

/// Whether the switch stands like this, and nothing is under way.
pub fn stands(state: &ShellState, on: bool) -> bool {
    let press = Press::Acts;
    head(state) == Some(&PluginHead::Switch { on, press })
}

pub fn press(live: &Live, command: PluginCommand) {
    live.dispatch(Command::Plugins(command));
}

/// Opens the page, and waits until the plugins stand on it.
pub async fn open_the_page(live: &Live, count: usize) -> ShellState {
    live.dispatch(Command::ShowPartySettings(PartySettingsPage::Plugins));
    live.until("the plugins", |state| {
        page(state).state == PluginsState::Ready && page(state).rows.len() == count
    })
    .await
}

/// What the dialog about channels has: the names, and which are on.
pub fn channels(state: &ShellState) -> Option<Vec<(&str, bool)>> {
    match &state.prompt {
        Some(Prompt::Plugin(PluginDialog::Channels(dialog))) => {
            let channels = dialog.channels.iter();
            Some(channels.map(|one| (&one.name[..], one.on)).collect())
        }
        _ => None,
    }
}
