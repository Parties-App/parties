//! What can be set of the plugin on show, and the bar under the page that
//! saves it.
//!
//! Each setting follows its own field, and the bar all of them: a letter that
//! is typed draws one line and the bar anew, and not the page.

use std::sync::atomic::{AtomicU64, Ordering};

use lurq::{
    app::{component::Component, ctx::Ctx, events::TextInputEvent},
    components::{Column, Row, Stack},
    layout::Alignment,
    node::{
        Element,
        border::{Border, BorderPlacement},
        color::Color,
    },
};
use parties_plugin_api::manifest::SettingKind;
use parties_proto::limits::MAX_PLUGIN_SETTING_LEN;

use super::super::{
    control::{INERT, Off, Role, Said, control},
    icon::{Icon, icon},
    list_popup::opens,
    party_settings::{FIELD, list_field, plain_button, role_badge},
    settings::switch,
    surface::{FILL, surfaced},
    tokens,
    unsaved_bar::{Unsaved, unsaved_bar},
};
use super::does;
use crate::{
    commands::{Command, PluginCommand},
    model::{ListField, PluginSettings, SettingName, SettingRow, SettingsUnsaved},
    msg,
    theme::{
        Surface, TextRole, Tokens,
        typography::{fixed, paragraph, text_input},
    },
    view_model::{SettingPlace, ShellModel},
};

/// The height of a setting, unless its words or its control need more.
const ROW: f32 = 64.0;
/// The width of a field.
const WIDTH: f32 = 220.0;
/// Between the words of a setting and its control.
const APART: f32 = 24.0;
/// How many roles are named before they are counted.
const NAMED_ROLES: usize = 2;

/// One setting of the plugin on show.
#[derive(Clone, PartialEq)]
pub(super) struct SettingProps {
    pub model: ShellModel,
    /// Its place in the list, which its ids are made of.
    pub place: usize,
    pub name: SettingName,
    /// The card has no room for a field beside the words.
    pub is_narrow: bool,
}

pub(super) struct Setting {
    /// The last time the keyboard was sent to a setting, as far as this one
    /// has seen.
    sent: AtomicU64,
}

impl Component for Setting {
    type Props = SettingProps;

    fn create(ctx: &mut Ctx) -> Self {
        // What was sent before this was drawn is over.
        let frame = ctx.props::<SettingProps>().model.settings_frame();
        let focus = frame.and_then(|frame| frame.focus);
        Self {
            sent: AtomicU64::new(focus.map_or(0, |focus| focus.number)),
        }
    }

    fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
        let tokens = tokens(ctx);
        let props = ctx.props::<SettingProps>().clone();
        let model = &props.model;
        let key = props.name.key.as_str();
        let found =
            (model.settings_frame().zip(model.setting_row(key))).zip(model.setting_place(key));
        let Some(((frame, row), place)) = found else {
            // Gone between two updates of the state.
            return Column::new();
        };
        let line = Line {
            tokens: &tokens,
            props: &props,
            frame: &frame,
            row: &row,
            fault: row.fault_text(),
            place: &place,
        };
        let drawn = line.draw();
        if let Some(focus) = &frame.focus {
            let before = self.sent.swap(focus.number, Ordering::Relaxed);
            if before != focus.number && focus.key == key {
                let node = place.node();
                ctx.focus_visible(&node);
                ctx.scroll_into_view(&node);
            }
        }
        drawn
    }
}

/// A setting as it is drawn now.
struct Line<'a> {
    tokens: &'a Tokens,
    props: &'a SettingProps,
    frame: &'a PluginSettings,
    row: &'a SettingRow,
    fault: Option<String>,
    place: &'a SettingPlace,
}

impl Line<'_> {
    fn id(&self, part: &str) -> String {
        format!("plugin-setting-{}{part}", self.props.place)
    }

    fn draw(&self) -> Column {
        let words = self.words();
        let control = self.control();
        let is_wide = !matches!(self.row.kind, SettingKind::Toggle { .. });
        let control = Column::new()
            .spacing(6.0)
            .child(control)
            .with_children(self.needed())
            .with_children(self.wrong());
        let control = if is_wide {
            control.width(WIDTH)
        } else {
            control
        };
        let line = Column::new()
            .id(self.id(""))
            .role(Role::Group)
            .called(&self.row.label)
            .width(FILL)
            .min_height(ROW)
            .padding_vertical(6.0);
        if self.props.is_narrow && is_wide {
            return line.spacing(8.0).child(words.width(FILL)).child(control);
        }
        line.child(
            Row::new()
                .width(FILL)
                .min_height(ROW - 12.0)
                .spacing(APART)
                .align_items(Alignment::Center)
                .child(words.flex(1.0))
                .child(control),
        )
    }

    fn words(&self) -> Column {
        let (tokens, row) = (self.tokens, self.row);
        let muted = |id: &str, words: &str| {
            paragraph(TextRole::Caption, tokens.text_muted, words)
                .id(self.id(id))
                .width(FILL)
        };
        let gone = msg::plugins_setting_role_gone();
        Column::new()
            .spacing(1.0)
            .child(
                paragraph(TextRole::Label, tokens.text, &row.label)
                    .id(self.id("-label"))
                    .width(FILL),
            )
            .with_children((!row.hint.is_empty()).then(|| muted("-hint", &row.hint)))
            .with_children(row.role_gone.then(|| muted("-gone", gone)))
    }

    /// "It cannot start without this."
    fn needed(&self) -> Option<Element> {
        let needed = msg::plugins_setting_needed();
        self.row.is_missing.then(|| {
            paragraph(TextRole::Caption, self.tokens.idle, needed)
                .id(self.id("-needed"))
                .into()
        })
    }

    /// What is wrong with the value: read out as it comes.
    fn wrong(&self) -> Option<Row> {
        let (tokens, fault) = (self.tokens, self.fault.as_ref()?);
        Some(
            Row::new()
                .max_width(WIDTH)
                .spacing(7.0)
                .child(icon(Icon::Warning, 13.0, tokens.danger_icon))
                .child(
                    paragraph(TextRole::Caption, tokens.danger_label, fault)
                        .id(self.id("-wrong"))
                        .describe("a11y_live", "polite")
                        .flex(1.0),
                ),
        )
    }

    /// The line around the control, as the setting stands.
    fn border(&self) -> Option<Color> {
        if self.fault.is_some() {
            Some(self.tokens.control_danger.border)
        } else if self.row.is_missing {
            Some(self.tokens.idle_line)
        } else {
            None
        }
    }

    /// What is said of the control to whoever does not see it: what stands
    /// around it.
    fn described(&self) -> String {
        let needed = msg::plugins_setting_needed();
        let parts = [
            Some(self.row.hint.as_str()),
            self.row.role_gone.then(msg::plugins_setting_role_gone),
            self.row.is_missing.then_some(needed),
            self.fault.as_deref(),
        ];
        let parts = parts.into_iter().flatten().filter(|part| !part.is_empty());
        parts
            .map(str::to_owned)
            .reduce(|said, next| crate::l10n::sentences(&said, &next))
            .unwrap_or_default()
    }

    fn press(
        &self,
        command: PluginCommand,
    ) -> impl Fn(lurq::app::events::MouseEvent) + Send + Sync + 'static {
        does(&self.props.model, command)
    }

    fn control(&self) -> Element {
        match &self.row.kind {
            SettingKind::Toggle { .. } => self.toggle(),
            SettingKind::Choice { .. } => self.choice(),
            SettingKind::Roles => self.roles(),
            SettingKind::Secret { .. } if self.row.is_set && !self.row.is_replaced => self.secret(),
            SettingKind::Text { .. } | SettingKind::Number { .. } | SettingKind::Secret { .. } => {
                self.field()
            }
        }
    }

    fn toggle(&self) -> Element {
        let on = &*self.row.text == "true";
        let button = control(self.tokens)
            .switched(on)
            .called(&self.row.label)
            .describe("a11y_description", self.described())
            .id(self.id("-switch"))
            .ref_element(self.place.node())
            .min_height(24.0)
            .align_items(Alignment::Center)
            .child(switch(self.tokens, on));
        if self.frame.rests {
            return button.opacity(INERT).off().into();
        }
        let turn = PluginCommand::TurnSetting {
            setting: self.props.name.clone(),
            on: !on,
        };
        button.on_click(self.press(turn)).into()
    }

    fn choice(&self) -> Element {
        let model = &self.props.model;
        let is_open = self.frame.choosing.as_ref() == Some(&self.row.key)
            && model
                .open_list()
                .is_some_and(|list| list.field == ListField::PluginSetting);
        let mut field = list_field(self.tokens, self.id("-field"), None, self.row.choice())
            .width(WIDTH)
            .called(&self.row.label)
            .expanded(is_open)
            .describe("a11y_description", self.described());
        if let Some(border) = self.border() {
            field = field.border(Border::new(1.0, border, BorderPlacement::Inside));
        }
        if self.frame.rests {
            let field = field.ref_element(self.place.node()).role(Role::Field);
            return field.opacity(INERT).off().into();
        }
        let open = Command::Plugins(PluginCommand::OpenChoices(self.props.name.clone()));
        let key = self.row.key.clone();
        let is_its_own = move |model: &ShellModel| {
            model.list_open_of(ListField::PluginSetting)
                && model.settings_frame().and_then(|frame| frame.choosing) == Some(key.clone())
        };
        opens(model, field, (open, self.place.node()), is_its_own).into()
    }

    fn roles(&self) -> Element {
        let tokens = self.tokens;
        let roles = &self.row.roles;
        let more = roles.len().saturating_sub(NAMED_ROLES);
        let more = (more > 0).then(|| {
            let more = msg::plugins_setting_more_roles(more);
            fixed(TextRole::Control, tokens.text_secondary, &more).id(self.id("-more"))
        });
        let badges = roles.iter().take(NAMED_ROLES).map(|role| {
            Row::new()
                .max_width(WIDTH)
                .child(role_badge(tokens, role, false).max_width(WIDTH))
        });
        let badges = (!roles.is_empty()).then(|| {
            Row::new()
                .id(self.id("-roles"))
                .width(FILL)
                .wrap()
                .spacing(6.0)
                .align_items(Alignment::Center)
                .with_children(badges)
                .with_children(more)
        });
        let named = crate::l10n::sentences(msg::plugins_choose_roles(), &self.row.label);
        let mut button = plain_button(tokens, self.id("-choose"), msg::plugins_choose_roles())
            .called(&named)
            .describe("a11y_description", self.described())
            .ref_element(self.place.node());
        if let Some(border) = self.border() {
            button = button.border(Border::new(1.0, border, BorderPlacement::Inside));
        }
        let choose = PluginCommand::ChooseRoles(self.props.name.clone());
        let button = if self.frame.rests {
            button.opacity(INERT).off()
        } else {
            button.on_click(self.press(choose))
        };
        Column::new()
            .width(FILL)
            .spacing(8.0)
            .with_children(badges)
            .child(button)
            .into()
    }

    /// A secret that is there, which nobody can see again.
    fn secret(&self) -> Element {
        let tokens = self.tokens;
        let button = plain_button(tokens, self.id("-replace"), msg::plugins_secret_replace())
            .describe("a11y_description", self.row.label.as_str());
        let replace = PluginCommand::ReplaceSecret(self.props.name.clone());
        let button = if self.frame.rests {
            button.opacity(INERT).off()
        } else {
            button.on_click(self.press(replace))
        };
        let there_is = paragraph(
            TextRole::Caption,
            tokens.text_muted,
            msg::plugins_secret_set(),
        );
        Row::new()
            .width(FILL)
            .spacing(12.0)
            .align_items(Alignment::Center)
            .child(there_is.id(self.id("-set")).flex(1.0))
            .child(button)
            .into()
    }

    fn field(&self) -> Element {
        let (tokens, model) = (self.tokens, &self.props.model);
        let (number, node) = self.place.round.get();
        let is_focused = node.focus_signal().get();
        let (left, name) = (model.clone(), self.props.name.clone());
        let input = text_input(
            TextRole::Body,
            tokens.text,
            tokens.text_muted,
            self.place.text.clone(),
        )
        .id(self.id("-input"))
        // Emptied, it is another field: what the toolkit kept to undo is gone
        // with the one before.
        .key(format!("plugin-setting-input-{number}"))
        .called(&self.row.label)
        .describe("a11y_description", self.described())
        .describe(
            "a11y_invalid",
            if self.fault.is_some() {
                "true"
            } else {
                "false"
            },
        )
        .disabled(self.frame.rests)
        .caret_color(tokens.accent)
        .selection_color(tokens.accent_line)
        .on_input(|event: TextInputEvent| {
            if event.new_value().len() > MAX_PLUGIN_SETTING_LEN {
                event.prevent_default();
            }
        })
        .on_blur(move || {
            let leave = PluginCommand::LeaveSetting(name.clone());
            left.dispatch(Command::Plugins(leave));
        })
        .flex(1.0);
        let input = if self.row.text.is_secret() {
            input.mask()
        } else {
            input
        };
        // As in the dialog of a PIN: a field that is off has no handle.
        let input = if self.frame.rests {
            input
        } else {
            input.ref_element(node)
        };
        let focused = is_focused.then_some(tokens.accent);
        let border = self.fault.as_ref().and(self.border()).or(focused);
        surfaced!(
            Row::new()
                .id(self.id("-field"))
                .width(WIDTH)
                .height(FIELD)
                .padding_horizontal(12.0)
                .align_items(Alignment::Center),
            Surface {
                border: border.or(self.border()).unwrap_or(tokens.field.border),
                ..tokens.field
            }
        )
        .opacity(if self.frame.rests { INERT } else { 1.0 })
        .child(input)
        .into()
    }
}

/// The settings of the plugin on show, under their title.
pub(super) fn rows(
    ctx: &mut Ctx,
    model: &ShellModel,
    settings: &PluginSettings,
    is_narrow: bool,
) -> Column {
    let list = Column::new().id("plugin-settings").width(FILL);
    let rows = settings.rows.iter().enumerate().map(|(place, row)| {
        let props = SettingProps {
            model: model.clone(),
            place,
            name: SettingName {
                plugin: settings.plugin.clone(),
                key: row.key.clone(),
            },
            is_narrow,
        };
        // Another setting in this place, or that of another party, is another.
        let key = format!("{}/{}/{}", settings.party.0, settings.plugin, row.key);
        ctx.mount_keyed::<Setting>(&key, props)
    });
    let rows: Vec<_> = rows.collect();
    list.with_children(rows)
}

/// The bar under the page: what is changed of the settings and not saved.
pub(in crate::components) struct SettingsBar;

impl Component for SettingsBar {
    type Props = ShellModel;

    fn create(_ctx: &mut Ctx) -> Self {
        Self
    }

    fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
        let tokens = tokens(ctx);
        let model = ctx.props::<ShellModel>().clone();
        let Some(settings) = model.settings_now() else {
            return Stack::new();
        };
        let unsaved = settings.unsaved().map(|unsaved| match unsaved {
            SettingsUnsaved::Change(line) => {
                Unsaved::change(line, settings.saving || settings.rests)
            }
            SettingsUnsaved::Problem(why) => Unsaved::Problem(why.to_owned()),
        });
        let of_it = |command: fn(String) -> PluginCommand| {
            Command::Plugins(command(settings.plugin.clone()))
        };
        let (reset, save) = (
            of_it(PluginCommand::ResetSettings),
            of_it(PluginCommand::SaveSettings),
        );
        unsaved_bar(&tokens, &model, "plugin-settings", unsaved, (reset, save))
    }
}
