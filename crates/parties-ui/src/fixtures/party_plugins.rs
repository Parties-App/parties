//! The plugins of the party of the fixtures, one in each way a plugin stands,
//! for the page "Plugins" of its settings.

mod adding;
mod settings;

pub use self::adding::{
    glass_plugin_not_added, glass_plugin_offered, glass_plugin_on_its_way, offered,
};
pub use self::settings::{
    edit_settings, glass_plugin_settings, glass_plugin_settings_changed,
    glass_plugin_settings_missing, glass_plugin_settings_wrong, setting_row,
};
use super::{Pictures, glass_party_settings};
use crate::{
    model::{
        AbilitySign, AdminChannel, NoticeLook, PartyPlugins, PartySettingsPage, PluginAbility,
        PluginApproval, PluginChannel, PluginChannels, PluginDetail, PluginDialog, PluginHead,
        PluginNotice, PluginRemoval, PluginRow, PluginTone, PluginsOffer, PluginsState, Press,
        Prompt, ShellState,
    },
    msg,
};

/// The ids of the plugins of the party.
pub const POKER: &str = "app.parties.poker";
pub const WORD_DUEL: &str = "org.example.word-duel";
pub const QUIZ_NIGHT: &str = "org.example.quiz-night";
pub const READING_CORNER: &str = "org.example.reading-corner";

/// The settings of the party on the page "Plugins", with a plugin on show.
pub fn glass_plugins(pictures: &Pictures, chosen: &str) -> ShellState {
    let mut state = glass_party_settings(pictures, PartySettingsPage::Plugins);
    edit(&mut state, |page| page.chosen = plugin(chosen));
    state
}

/// Changes what stands on the page.
pub fn edit(state: &mut ShellState, change: impl FnOnce(&mut PartyPlugins)) {
    change(std::sync::Arc::make_mut(&mut state.party_admin.plugins));
}

/// The page as somebody sees it who manages the party and does not own it.
pub fn glass_plugins_of_a_manager(pictures: &Pictures) -> ShellState {
    let mut state = glass_plugins(pictures, POKER);
    state.party.owned = false;
    edit(&mut state, |page| {
        page.is_owner = false;
        if let Some(chosen) = &mut page.chosen {
            chosen.removes = None;
        }
        for row in &mut page.rows {
            if row.id == QUIZ_NIGHT {
                msg::plugins_is_update_other().clone_into(&mut row.stands);
            }
        }
    });
    state
}

/// The server turned all plugins off.
pub fn glass_plugins_all_off(pictures: &Pictures) -> ShellState {
    let mut state = glass_plugins(pictures, POKER);
    edit(&mut state, |page| {
        page.all_off = PluginsOffer::Offered;
        for row in &mut page.rows {
            if row.id != QUIZ_NIGHT {
                msg::plugins_is_off_since().clone_into(&mut row.stands);
                row.tone = PluginTone::Danger;
            }
        }
        if let Some(chosen) = &mut page.chosen {
            chosen.head = PluginHead::Switch {
                on: false,
                press: Press::Acts,
            };
            chosen.uses = msg::plugins_uses_files("2.0 MB");
        }
    });
    state
}

/// The party has no plugin.
pub fn glass_no_plugins(pictures: &Pictures) -> ShellState {
    let mut state = glass_plugins(pictures, POKER);
    edit(&mut state, |page| {
        page.rows.clear();
        page.chosen = None;
    });
    state
}

/// The page with a plugin that stands so, and with what is said of that.
fn glass_plugins_saying(
    pictures: &Pictures,
    chosen: &str,
    stands: &str,
    notice: PluginNotice,
) -> ShellState {
    let mut state = glass_plugins(pictures, chosen);
    edit(&mut state, |page| {
        for row in page.rows.iter_mut().filter(|row| row.id == chosen) {
            stands.clone_into(&mut row.stands);
            row.tone = match notice.look {
                NoticeLook::Danger => PluginTone::Danger,
                NoticeLook::Warning => PluginTone::Warning,
                NoticeLook::Line | NoticeLook::Neutral => PluginTone::Muted,
            };
        }
        if let Some(chosen) = &mut page.chosen {
            chosen.notices = vec![notice];
        }
    });
    state
}

/// A plugin that has no room beside the others.
pub fn glass_plugins_without_room(pictures: &Pictures) -> ShellState {
    let notice = PluginNotice {
        look: NoticeLook::Warning,
        title: msg::plugins_without_room().to_owned(),
        text: msg::plugins_without_room_text().to_owned(),
    };
    let mut state = glass_plugins_saying(pictures, POKER, msg::plugins_is_without_room(), notice);
    edit(&mut state, |page| {
        if let Some(chosen) = &mut page.chosen {
            chosen.uses = msg::plugins_uses_files("2.0 MB");
        }
    });
    state
}

/// A plugin that stopped and is not started again.
pub fn glass_plugins_stopped_for_good(pictures: &Pictures) -> ShellState {
    let notice = PluginNotice {
        look: NoticeLook::Danger,
        title: msg::plugins_stopped().to_owned(),
        text: crate::l10n::sentences(msg::plugins_because_fault(), msg::plugins_stopped_retry()),
    };
    glass_plugins_saying(pictures, WORD_DUEL, msg::plugins_is_stopped(), notice)
}

/// A plugin that was added and asks for the first time.
pub fn glass_plugins_new(pictures: &Pictures) -> ShellState {
    let notice = PluginNotice {
        look: NoticeLook::Warning,
        title: msg::plugins_new().to_owned(),
        text: msg::plugins_new_text().to_owned(),
    };
    let new = msg::plugins_is_new();
    let mut state = glass_plugins_saying(pictures, QUIZ_NIGHT, new, notice);
    edit(&mut state, |page| {
        let Some(chosen) = &mut page.chosen else {
            return;
        };
        if let PluginHead::Approve { turns_on, .. } = &mut chosen.head {
            *turns_on = true;
        }
        for ability in chosen.abilities.iter_mut().flatten() {
            ability.is_new = false;
        }
    });
    state
}

/// A plugin that runs and has a word of its own to say.
pub fn glass_plugins_with_its_word(pictures: &Pictures) -> ShellState {
    let words = "Chips are for play and worth nothing. A table that nobody sits at closes.";
    let notice = PluginNotice {
        look: NoticeLook::Warning,
        title: msg::plugins_says().to_owned(),
        text: words.to_owned(),
    };
    let mut state = glass_plugins_saying(pictures, POKER, msg::plugins_is_on(), notice);
    edit(&mut state, |page| page.rows[0].tone = PluginTone::Muted);
    state
}

/// The dialog of the channels of the plugin on show.
pub fn glass_plugin_channels(pictures: &Pictures) -> ShellState {
    let mut state = glass_plugins(pictures, POKER);
    state.prompt = channels(&state).map(Prompt::Plugin);
    state
}

/// The question before the plugin on show is removed.
pub fn glass_plugin_remove(pictures: &Pictures) -> ShellState {
    let mut state = glass_plugins(pictures, POKER);
    state.prompt = removal(&state).map(Prompt::Plugin);
    state
}

/// The page of the fixtures: all plugins, the first on show.
pub(super) fn plugins() -> PartyPlugins {
    let stand = |id: &str| match id {
        POKER => (msg::plugins_is_on().to_owned(), PluginTone::Muted),
        WORD_DUEL => (msg::plugins_is_stopped_until("21:52"), PluginTone::Danger),
        QUIZ_NIGHT => (msg::plugins_is_update().to_owned(), PluginTone::Warning),
        _ => (msg::plugins_is_off().to_owned(), PluginTone::Muted),
    };
    let ids = [POKER, WORD_DUEL, QUIZ_NIGHT, READING_CORNER];
    let rows = ids.into_iter().filter_map(plugin).map(|detail| {
        let (stands, tone) = stand(&detail.id);
        PluginRow {
            id: detail.id,
            name: detail.name,
            icon: None,
            stands,
            tone,
        }
    });
    PartyPlugins {
        state: PluginsState::Ready,
        rows: rows.collect(),
        chosen: plugin(POKER),
        is_owner: true,
        adds: Press::Acts,
        on_its_way: None,
        all_off: PluginsOffer::None,
        nobody_may: PluginsOffer::None,
    }
}

fn ability(sign: AbilitySign, what: String, means: &str) -> PluginAbility {
    PluginAbility {
        sign,
        what,
        means: means.to_owned(),
        is_new: false,
    }
}

/// A plugin of the fixtures, as its detail shows it.
pub(super) fn plugin(id: &str) -> Option<PluginDetail> {
    let turned = |on: bool| PluginHead::Switch {
        on,
        press: Press::Acts,
    };
    let writes = ability(
        AbilitySign::Write,
        msg::plugins_may_write().to_owned(),
        msg::plugins_may_write_hint(),
    );
    let keeps = ability(
        AbilitySign::Files,
        msg::plugins_may_keep(&msg::common_megabytes(200)),
        msg::plugins_may_keep_hint(),
    );
    let detail = |name: &str, head: PluginHead, about: [&str; 3], uses: String| PluginDetail {
        id: id.to_owned(),
        name: name.to_owned(),
        icon: None,
        summary: about[0].to_owned(),
        version: msg::plugins_about(about[1], about[2]),
        head,
        notices: Vec::new(),
        abilities: Some(Vec::new()),
        settings: None,
        channels: crate::l10n::list(&["General".to_owned(), "Late night".to_owned()]),
        channels_open: true,
        uses,
        removes: Some(true),
    };
    Some(match id {
        POKER => detail(
            "Poker",
            turned(true),
            ["For 2 to 9 people, with play chips.", "1.0.0", "Parties"],
            msg::plugins_uses_both("41.0 MB", "2.0 MB"),
        ),
        WORD_DUEL => PluginDetail {
            notices: vec![PluginNotice {
                look: NoticeLook::Danger,
                title: msg::plugins_stopped_until("21:52"),
                text: crate::l10n::sentences(
                    msg::plugins_because_memory(),
                    &msg::plugins_goes_on("Harbour Works"),
                ),
            }],
            abilities: Some(vec![writes, keeps]),
            ..detail(
                "Word Duel",
                turned(true),
                ["Two teams, one word.", "0.4.2", "Harbour Works"],
                msg::plugins_uses_files("48.0 MB"),
            )
        },
        QUIZ_NIGHT => {
            let mut internet = ability(
                AbilitySign::Internet,
                msg::plugins_may_reach("api.quiz.example"),
                msg::plugins_may_reach_one(),
            );
            internet.is_new = true;
            PluginDetail {
                notices: vec![PluginNotice {
                    look: NoticeLook::Line,
                    title: String::new(),
                    text: msg::plugins_update_text().to_owned(),
                }],
                abilities: Some(vec![writes, internet]),
                ..detail(
                    "Quiz Night",
                    PluginHead::Approve {
                        approval: PluginApproval {
                            plugin: id.to_owned(),
                            version: "2.0.0".to_owned(),
                            capabilities: Vec::new(),
                            sha512: Vec::new(),
                        },
                        turns_on: false,
                        press: Press::Acts,
                    },
                    ["Questions for the whole room.", "2.0.0", "Harbour Works"],
                    msg::plugins_uses_files("5.5 MB"),
                )
            }
        }
        READING_CORNER => detail(
            "Reading Corner",
            turned(false),
            ["One page at a time, together.", "1.1.0", "Mila"],
            msg::plugins_uses_unknown().to_owned(),
        ),
        _ => return None,
    })
}

/// Where the plugin on show works: the rooms its line names.
pub(super) fn channels(state: &ShellState) -> Option<PluginDialog> {
    let chosen = state.party_admin.plugins.chosen.as_ref()?;
    let rooms = state.voice_rooms.iter().map(|room| PluginChannel {
        channel: AdminChannel::Voice(room.id),
        name: room.name.clone(),
        on: chosen.channels.contains(&room.name),
    });
    Some(PluginDialog::Channels(PluginChannels {
        plugin: chosen.id.clone(),
        name: chosen.name.clone(),
        channels: rooms.collect(),
        elsewhere: true,
    }))
}

pub(super) fn removal(state: &ShellState) -> Option<PluginDialog> {
    let chosen = state.party_admin.plugins.chosen.as_ref()?;
    Some(PluginDialog::Remove(PluginRemoval {
        plugin: chosen.id.clone(),
        name: chosen.name.clone(),
        files: Some("2.0 MB".to_owned()),
        keep_files: true,
        removing: false,
    }))
}
