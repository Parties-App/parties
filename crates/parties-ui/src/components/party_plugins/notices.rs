//! What has to be said of a plugin, or of all of them, in a block with a line
//! around it.

use lurq::{
    components::{Button, Column, Row},
    layout::Alignment,
    node::color::Color,
};

use super::super::{
    control::{INERT, Role, Said, Waits},
    party_settings::plain_button,
    surface::{FILL, surfaced},
};
use super::{adding, does};
use crate::{
    commands::PluginCommand,
    model::{NoticeLook, PartyPlugins, PluginNotice, PluginsOffer},
    msg,
    theme::{
        Surface, TextRole, Tokens, metrics::PANEL_GAP, tokens::RADIUS_BLOCK, typography::paragraph,
    },
    view_model::ShellModel,
};

/// Between two notices that stand under each other.
pub(super) const APART: f32 = 8.0;

/// The surface of a notice, and the colour of its title.
const fn colors(tokens: &Tokens, look: NoticeLook) -> (Surface, Color) {
    match look {
        NoticeLook::Line | NoticeLook::Neutral => (tokens.block, tokens.text),
        NoticeLook::Warning => (tokens.notice_warning, tokens.idle),
        NoticeLook::Danger => (
            Surface {
                radius: RADIUS_BLOCK,
                ..tokens.control_danger
            },
            tokens.danger_label,
        ),
    }
}

fn block(
    tokens: &Tokens,
    id: String,
    (look, title, text): (NoticeLook, &str, &str),
    button: Option<Button>,
) -> Row {
    let (surface, color) = colors(tokens, look);
    let role = if look == NoticeLook::Danger {
        Role::Alert
    } else {
        Role::Status
    };
    surfaced!(
        Row::new()
            .role(role)
            .id(id)
            .width(FILL)
            .padding_vertical(12.0)
            .padding_horizontal(16.0)
            .spacing(16.0)
            .align_items(Alignment::Center),
        surface
    )
    .child(
        Column::new()
            .flex(1.0)
            .spacing(2.0)
            .child(paragraph(TextRole::LabelStrong, color, title))
            .child(paragraph(TextRole::Caption, tokens.text_secondary, text)),
    )
    .with_children(button)
}

/// A notice of the plugin that is on show.
pub(super) fn of_plugin(tokens: &Tokens, (place, notice): (usize, &PluginNotice)) -> Row {
    let id = format!("plugin-notice-{place}");
    if notice.look == NoticeLook::Line {
        let words = paragraph(TextRole::Body, tokens.text_secondary, &notice.text);
        return Row::new()
            .role(Role::Status)
            .id(id)
            .width(FILL)
            .child(words.flex_shrink(1.0));
    }
    let says = (notice.look, notice.title.as_str(), notice.text.as_str());
    block(tokens, id, says, None)
}

/// What is on its way and what concerns all plugins, over both cards.
pub(super) fn over_both(
    tokens: &Tokens,
    model: &ShellModel,
    plugins: &PartyPlugins,
    stop: &adding::Stop,
) -> Option<Column> {
    let button = |offer: PluginsOffer, id: &str, label: &str, does_it: PluginCommand| {
        let button = plain_button(tokens, id, label);
        match offer {
            PluginsOffer::Offered => Some(button.on_click(does(model, does_it))),
            PluginsOffer::UnderWay => Some(button.opacity(INERT).waits()),
            PluginsOffer::None | PluginsOffer::Said => None,
        }
    };
    let all_off = (plugins.all_off != PluginsOffer::None).then(|| {
        let leave = button(
            plugins.all_off,
            "plugins-leave-off",
            msg::plugins_all_off_leave(),
            PluginCommand::LeaveRestOff,
        );
        let says = (
            NoticeLook::Danger,
            msg::plugins_all_off(),
            msg::plugins_all_off_text(),
        );
        block(tokens, "plugins-all-off".to_owned(), says, leave)
    });
    let nobody_may = (plugins.nobody_may != PluginsOffer::None).then(|| {
        let allow = button(
            plugins.nobody_may,
            "plugins-allow-everybody",
            msg::plugins_allow_everybody(),
            PluginCommand::AllowEverybody,
        );
        let says = (
            NoticeLook::Neutral,
            msg::plugins_nobody_may(),
            msg::plugins_nobody_may_text(),
        );
        block(tokens, "plugins-nobody-may".to_owned(), says, allow)
    });
    let on_its_way = plugins.on_its_way.as_ref();
    let on_its_way = on_its_way.map(|one| adding::notice(tokens, model, one, stop));
    let notices = on_its_way.into_iter().chain(all_off).chain(nobody_may);
    let notices: Vec<Row> = notices.collect();
    (!notices.is_empty()).then(|| {
        let gap = if notices.len() > 1 { APART } else { PANEL_GAP };
        Column::new()
            .width(FILL)
            .spacing(gap)
            .with_children(notices)
    })
}
