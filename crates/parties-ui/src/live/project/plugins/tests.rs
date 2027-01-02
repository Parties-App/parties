//! What the page says of a plugin: every row of the tables in
//! `docs/design/specs/plugins.md`, and what a server may say besides.

use parties_core::PluginList;
use parties_proto::plugins::ListedPlugin;
use parties_proto::v2;

use super::super::super::effect::PluginCall;
use super::super::super::source::{SessionKey, Sources};
use super::super::super::testing::plugins::{MUSIC, listed, with_plugins};
use super::super::super::testing::{NOW, data};
use super::super::super::view::ViewState;
use super::super::project;
use crate::model::{PartyId, PartyPlugins, PartySettingsPage, PluginDetail, PluginRow, View};

mod abilities;
mod hostile;
mod settings;
mod stands;
mod words;

/// "Music" with all the words a package has.
fn music() -> ListedPlugin {
    let mut plugin = listed(MUSIC, "Music");
    plugin.info.summary = "Plays a round.".to_owned();
    plugin.info.publisher = "Harbour Works".to_owned();
    plugin
}

/// The page with these plugins in `sources`, as a list that just came gives
/// them.
fn page_of(sources: &Sources, plugins: Vec<ListedPlugin>) -> PartyPlugins {
    let mut view = ViewState::new(true, "Mila");
    view.front = Some(1);
    view.view = View::Party(PartyId(1));
    view.party_settings = Some(PartySettingsPage::Plugins);
    let held = &mut view.admin.plugins;
    held.open_page(SessionKey(1));
    let running = &sources.sessions[0].data.plugins.running;
    let ask = held.follow(true, running).expect("a list is asked for");
    let PluginCall::List(number) = ask.call else {
        panic!("a list: {:?}", ask.call);
    };
    let list = PluginList {
        plugins,
        included: Vec::new(),
        is_reading_included: false,
        number: 1,
    };
    held.listed(SessionKey(1), number, Some(list), NOW);
    let state = project(sources, &view, NOW);
    PartyPlugins::clone(&state.party_admin.plugins)
}

/// What the page says of one plugin: its row, and the detail.
fn told(owns: bool, plugin: ListedPlugin) -> (PluginRow, PluginDetail) {
    let mut page = page_of(&with_plugins(owns), vec![plugin]);
    let detail = page.chosen.take().expect("the first is on show");
    (page.rows.remove(0), detail)
}

/// What the owner is told of "Music" once `change` was made to it.
fn owner(change: impl FnOnce(&mut v2::PluginInfo)) -> (PluginRow, PluginDetail) {
    let mut plugin = music();
    change(&mut plugin.info);
    told(true, plugin)
}
