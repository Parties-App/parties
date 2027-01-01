//! The page "Plugins" of the settings of a party: the list of them, and what
//! there is to say and to do about the one that was chosen.
//!
//! Both cards are as high as the page and scroll by themselves. Every text of
//! a plugin is drawn as it is, with no links in it.

mod adding;
mod detail;
mod list;
mod notices;
mod settings;

pub(super) use self::list::sign;
pub(super) use self::{
    adding::{AddPlace, button as add_from_file},
    detail::ability_row,
    settings::SettingsBar,
};

use std::{
    sync::{Mutex, PoisonError},
    time::Duration,
};

use lurq::{
    app::{component::Component, ctx::Ctx},
    components::{Column, Row, Stack},
    core::ElementRef,
    layout::Alignment,
    node::Element,
};

use super::{
    control::{Role, Said},
    icon::Icon,
    profile_card::action,
    surface::{FILL, glass},
    tokens,
    waits::Wait,
};
use crate::{
    commands::{Command, PluginCommand},
    model::{PartyPlugins as Plugins, PluginDialog, PluginsState, Prompt},
    msg,
    theme::{
        TextRole, Tokens,
        metrics::{PANEL_GAP, SIDE_PANEL_WIDTH},
        typography::{paragraph, text},
    },
    view_model::ShellModel,
};

/// The width of the card with the list, and what it goes down to where the
/// detail would have less than [`DETAIL_LEAST`] beside it.
const LIST: f32 = 300.0;
const LIST_NARROW: f32 = 220.0;
const DETAIL_LEAST: f32 = 480.0;
/// From this width of the detail on, the field of a setting has room beside
/// its words.
const DETAIL_WIDE: f32 = 560.0;
/// How long the list may take before the page says that it waits.
const SAYS_IT_WAITS: Duration = Duration::from_millis(600);

/// Presses of the page.
fn does(
    model: &ShellModel,
    command: PluginCommand,
) -> impl Fn(lurq::app::events::MouseEvent) + Send + Sync + 'static {
    model.command(Command::Plugins(command))
}

/// The width of the card with the list in a window this wide.
fn list_width(window: f32) -> f32 {
    let page = window - SIDE_PANEL_WIDTH - 3.0 * PANEL_GAP;
    if page - LIST - PANEL_GAP < DETAIL_LEAST {
        LIST_NARROW
    } else {
        LIST
    }
}

/// The width of the detail in a window this wide.
fn detail_width(window: f32) -> f32 {
    window - SIDE_PANEL_WIDTH - 3.0 * PANEL_GAP - list_width(window) - PANEL_GAP
}

/// The window, and the button in the head of the page.
#[derive(Clone)]
pub(super) struct PluginsProps {
    model: ShellModel,
    add: AddPlace,
}

impl PluginsProps {
    pub(super) const fn new(model: ShellModel, add: AddPlace) -> Self {
        Self { model, add }
    }
}

/// The button keeps its place as long as the page is there.
impl PartialEq for PluginsProps {
    fn eq(&self, other: &Self) -> bool {
        self.model == other.model
    }
}

pub(super) struct PartyPlugins {
    slow: Wait,
    stop: adding::Stop,
    /// The row of the plugin that is on show.
    current: ElementRef,
    /// The plugin the dialog of the last render asked about removing.
    removing: Mutex<Option<String>>,
}

impl Component for PartyPlugins {
    type Props = PluginsProps;

    fn create(ctx: &mut Ctx) -> Self {
        Self {
            slow: Wait::new(ctx, SAYS_IT_WAITS),
            stop: adding::Stop::new(),
            current: ElementRef::new(),
            removing: Mutex::new(None),
        }
    }

    fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
        let tokens = tokens(ctx);
        let PluginsProps { model, add } = ctx.props::<PluginsProps>().clone();
        let plugins = model.plugins();
        let a_dialog_is_open = model.prompt().is_some();
        self.stop.follow(ctx, &add, &plugins, a_dialog_is_open);
        if self.was_removed(&model, &plugins) && model.pressed_by_key() {
            // The button that opened the dialog went with its plugin.
            ctx.focus(&self.current);
        }
        let says_it_waits = self.slow.follow(plugins.state == PluginsState::Loading);
        let window = ctx.window().logical_width();
        let list_width = list_width(window);
        let is_narrow = detail_width(window) < DETAIL_WIDE;
        let page = Column::new()
            .width(FILL)
            .flex(1.0)
            .min_height(0.0)
            .spacing(PANEL_GAP)
            .with_children(notices::over_both(&tokens, &model, &plugins, &self.stop));
        if plugins.state == PluginsState::Failed {
            return page.child(failed(&tokens, &model));
        }
        let outline = plugins.state == PluginsState::Loading && says_it_waits;
        let detail = match &plugins.chosen {
            Some(chosen) => {
                let settings = chosen.settings.as_ref();
                let settings = settings
                    .filter(|settings| !settings.rows.is_empty())
                    .map(|settings| settings::rows(ctx, &model, settings, is_narrow));
                detail::card(&tokens, &model, chosen, plugins.is_owner, settings)
            }
            None => detail::none(&tokens),
        };
        let list = list::card(&tokens, &model, &plugins, &self.current, outline);
        page.child(
            Row::new()
                .width(FILL)
                .flex(1.0)
                .min_height(0.0)
                .spacing(PANEL_GAP)
                .child(list.width(list_width))
                .child(detail.flex(1.0)),
        )
    }
}

impl PartyPlugins {
    /// Whether the plugin the dialog asked about in the last render is gone
    /// now, and the dialog with it.
    fn was_removed(&self, model: &ShellModel, plugins: &Plugins) -> bool {
        let asked = match model.prompt() {
            Some(Prompt::Plugin(PluginDialog::Remove(removal))) => Some(removal.plugin),
            _ => None,
        };
        let is_open = asked.is_some();
        let mut removing = self.removing.lock().unwrap_or_else(PoisonError::into_inner);
        let before = std::mem::replace(&mut *removing, asked);
        !is_open && before.is_some_and(|id| plugins.rows.iter().all(|row| row.id != id))
    }
}

/// The list never came, in place of both cards.
fn failed(tokens: &Tokens, model: &ShellModel) -> Stack {
    let words = paragraph(
        TextRole::Body,
        tokens.text_secondary,
        msg::failed_load_plugins(),
    );
    let again = action(
        tokens,
        "plugins-retry",
        Icon::Retry,
        msg::common_try_again(),
        false,
    );
    let content = Row::new()
        .role(Role::Alert)
        .width(FILL)
        .padding(24.0)
        .align_items(Alignment::Center)
        .child(
            Column::new()
                .flex(1.0)
                .spacing(12.0)
                .child(words.id("plugins-failed-text"))
                .child(again.on_click(does(model, PluginCommand::Load))),
        );
    glass(&tokens.panel_reading, content)
        .id("plugins-failed")
        .width(FILL)
}

/// A line of the page that is a heading of what stands under it.
fn title(tokens: &Tokens, content: &str) -> lurq::components::Text {
    text(TextRole::Title, tokens.text, content)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The window sizes of the specification, and the two on either side of
    /// where the list gives way.
    #[test]
    fn the_detail_keeps_its_least_width_and_the_list_gives_way() {
        assert_eq!([1440.0, 1280.0, 1092.0].map(list_width), [LIST; 3]);
        assert_eq!([1091.0, 1020.0].map(list_width), [LIST_NARROW; 2]);
        for window in [1440.0, 1280.0, 1092.0, 1091.0, 1020.0] {
            assert!(
                detail_width(window) >= DETAIL_LEAST,
                "{window}: {}",
                detail_width(window)
            );
        }
    }
}
