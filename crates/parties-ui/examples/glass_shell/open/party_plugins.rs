//! The page "Plugins" of the party settings and its dialogs, for `--open`.

#[path = "party_plugins/settings.rs"]
mod settings;

use parties_ui::{
    ShellModel,
    fixtures::party_plugins::{
        POKER, QUIZ_NIGHT, READING_CORNER, WORD_DUEL, edit, glass_no_plugins,
        glass_plugin_channels, glass_plugin_not_added, glass_plugin_offered,
        glass_plugin_on_its_way, glass_plugin_remove, glass_plugins, glass_plugins_all_off,
        glass_plugins_new, glass_plugins_of_a_manager, glass_plugins_stopped_for_good,
        glass_plugins_with_its_word, glass_plugins_without_room,
    },
    model::{PartyPlugins, PluginHead, PluginStep, PluginsOffer, PluginsState, Press, ShellState},
};

/// Opens what `name` says about the plugins of the party. Whether there is
/// such a thing.
pub fn open(model: &ShellModel, name: &str) -> bool {
    if settings::open(model, name) {
        return true;
    }
    let pictures = super::pictures();
    let state = match name {
        "party-plugins" => glass_plugins(&pictures, POKER),
        "party-plugins-stopped" => glass_plugins(&pictures, WORD_DUEL),
        "party-plugins-update" => glass_plugins(&pictures, QUIZ_NIGHT),
        "party-plugins-off" => glass_plugins(&pictures, READING_CORNER),
        "party-plugins-turning" => page(|page| {
            if let Some(chosen) = &mut page.chosen {
                chosen.head = PluginHead::Switch {
                    on: true,
                    press: Press::Waits,
                };
            }
        }),
        "party-plugins-all-off" => glass_plugins_all_off(&pictures),
        "party-plugins-nobody-may" => page(|page| page.nobody_may = PluginsOffer::Offered),
        "party-plugins-both" => page(|page| {
            page.nobody_may = PluginsOffer::Offered;
            page.all_off = PluginsOffer::Offered;
        }),
        "party-plugins-none" => glass_no_plugins(&pictures),
        "party-plugins-loading" => page(|page| *page = PartyPlugins::default()),
        "party-plugins-failed" => page(|page| page.state = PluginsState::Failed),
        "party-plugins-manager" => glass_plugins_of_a_manager(&pictures),
        "party-plugins-no-room" => glass_plugins_without_room(&pictures),
        "party-plugins-says" => glass_plugins_with_its_word(&pictures),
        "party-plugins-stopped-for-good" => glass_plugins_stopped_for_good(&pictures),
        "party-plugins-new" => glass_plugins_new(&pictures),
        "party-plugins-channels" => glass_plugin_channels(&pictures),
        "party-plugins-remove" => glass_plugin_remove(&pictures),
        "party-plugins-reading" => glass_plugin_on_its_way(&pictures, PluginStep::Reading),
        "party-plugins-sending" => glass_plugin_on_its_way(&pictures, PluginStep::Sending(40)),
        "party-plugins-checking" => glass_plugin_on_its_way(&pictures, PluginStep::Checking),
        "party-plugins-offered" => glass_plugin_offered(&pictures, false),
        "party-plugins-offered-update" => glass_plugin_offered(&pictures, true),
        "party-plugins-not-added" => glass_plugin_not_added(&pictures),
        "party-plugins-long" => page(long),
        _ => return false,
    };
    model.apply(state);
    true
}

fn page(change: impl FnOnce(&mut PartyPlugins)) -> ShellState {
    let mut state = glass_plugins(&super::pictures(), POKER);
    edit(&mut state, change);
    state
}

/// As many plugins as a party may have, with names and lists as long as they
/// may be.
fn long(page: &mut PartyPlugins) {
    let name = "The plugin with the longest name that anybody could think of in one evening";
    let row = page.rows[0].clone();
    page.rows = (0..32)
        .map(|n| {
            let mut row = row.clone();
            row.id = format!("org.example.plugin-{n}");
            row.name = format!("{name} {n}");
            row
        })
        .collect();
    if let Some(chosen) = &mut page.chosen {
        chosen.id.clone_from(&page.rows[0].id);
        chosen.name.clone_from(&page.rows[0].name);
        chosen.summary = "It says a lot about itself, and then it says some more. ".repeat(4);
        let room = "a room whose name is as long as the name of a channel may ever become";
        chosen.channels = format!("First {room}, second {room} and 498 more");
    }
}
