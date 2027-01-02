//! The colours of a page, and what is around and behind its nodes.
//!
//! What is faded is drawn in paler colours ([`Paint`]) and never as a whole: for
//! that the toolkit draws it into a picture of its own first, as large as the
//! window, and a page can have two thousand of them. So where one faded thing
//! lies on another, that one shows through a little.

use std::{borrow::Cow, ops::Deref};

use lurq::{
    components::{Button, Column, Rect, Row, ScrollHorizontal, ScrollVertical, Stack, Text},
    node::{BoxShadow, Gradient, color::Color as Drawn},
};
use parties_plugin_api::page::{
    Color, Fill, Shadow as Throws, Style, TextRole as Role, ThemeColor,
};

use super::node::Drawing;
use crate::theme::{Surface, TextRole, Tokens, tokens::CARD_SHADOW};

/// The colours a node is drawn in: those of the client, as pale as the node is.
pub(super) struct Paint<'a> {
    /// As they are where nothing is faded.
    pub full: &'a Tokens,
    tokens: Cow<'a, Tokens>,
    /// From 0 to 1.
    pub seen: f32,
}

impl Deref for Paint<'_> {
    type Target = Tokens;

    fn deref(&self) -> &Tokens {
        &self.tokens
    }
}

impl<'a> Paint<'a> {
    pub fn of(full: &'a Tokens, seen: f32) -> Self {
        let tokens = if seen < 1.0 {
            Cow::Owned(pale(full, seen))
        } else {
            Cow::Borrowed(full)
        };
        Self { full, tokens, seen }
    }

    /// Each word of a page for a colour is one of the client's, so that it follows
    /// the light the user chose.
    pub fn color(&self, color: Color) -> Drawn {
        match color {
            Color::Rgba([red, green, blue, seen]) => {
                faded(Drawn::new(red, green, blue, seen), self.seen)
            }
            Color::Theme(ThemeColor::Surface) => faded(self.ground(), self.seen),
            Color::Theme(ThemeColor::Raised) => self.block.fill,
            Color::Theme(ThemeColor::Line) => self.divider,
            Color::Theme(ThemeColor::Ink) => self.text,
            Color::Theme(ThemeColor::QuietInk) => self.text_secondary,
            Color::Theme(ThemeColor::Accent) => self.accent,
            Color::Theme(ThemeColor::Good) => self.online,
            Color::Theme(ThemeColor::Warning) => self.idle,
            Color::Theme(ThemeColor::Danger) => self.danger_label,
        }
    }

    /// The colour of texts and symbols, if the page has one for them.
    pub fn ink(&self, style: &Style, own: Drawn) -> Drawn {
        style.ink.map_or(own, |ink| self.color(ink))
    }
}

fn faded(color: Drawn, seen: f32) -> Drawn {
    color.with_alpha((f32::from(color.a()) * seen).round() as u8)
}

/// All of `tokens` that something in this module's directory draws with.
fn pale(tokens: &Tokens, seen: f32) -> Tokens {
    let one = |color| faded(color, seen);
    let surface = |surface: Surface| Surface {
        fill: one(surface.fill),
        border: one(surface.border),
        ..surface
    };
    Tokens {
        accent: one(tokens.accent),
        accent_text: one(tokens.accent_text),
        on_accent: one(tokens.on_accent),
        focus_ring: one(tokens.focus_ring),
        text: one(tokens.text),
        text_secondary: one(tokens.text_secondary),
        online: one(tokens.online),
        idle: one(tokens.idle),
        danger_label: one(tokens.danger_label),
        divider: one(tokens.divider),
        scrollbar_thumb: one(tokens.scrollbar_thumb),
        switch_track: one(tokens.switch_track),
        switch_knob: one(tokens.switch_knob),
        slider_thumb: one(tokens.slider_thumb),
        text_muted: one(tokens.text_muted),
        accent_line: one(tokens.accent_line),
        field: surface(tokens.field),
        block: surface(tokens.block),
        control: surface(tokens.control),
        control_hover: surface(tokens.control_hover),
        control_danger: surface(tokens.control_danger),
        monogram_top: one(tokens.monogram_top),
        monogram_bottom: one(tokens.monogram_bottom),
        monogram_border: one(tokens.monogram_border),
        ..*tokens
    }
}

/// The role of the client a role of a page is.
pub(super) const fn role(role: Role) -> TextRole {
    match role {
        Role::Title => TextRole::HeadingLarge,
        Role::Heading => TextRole::Title,
        Role::Body => TextRole::Body,
        Role::Caption => TextRole::Caption,
        Role::Number | Role::Strong => TextRole::BodyStrong,
        Role::Label => TextRole::Label,
        Role::Detail => TextRole::Detail,
    }
}

/// The colour of a text that has none of its own: what stands under something
/// is quieter than that.
pub(super) fn ink_of(paint: &Paint<'_>, style: &Style, role: Role) -> Drawn {
    let own = match role {
        Role::Caption | Role::Detail => paint.text_secondary,
        _ => paint.text,
    };
    paint.ink(style, own)
}

/// How wide the line around a node is, in pixels of the page.
pub(super) const LINE: f32 = 1.0;

/// What is behind a node and around it.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Look {
    pub fill: Option<Filling>,
    pub border: Option<Drawn>,
    pub radius: f32,
    pub shadow: Option<BoxShadow>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Filling {
    Even(Drawn),
    /// 0 degrees point up and 90 to the right.
    Linear(f32, [Drawn; 2]),
    /// As far from the middle to the edge on every side: a circle in a square
    /// and an ellipse in anything else.
    Radial([Drawn; 2]),
}

impl Look {
    pub fn of(paint: &Paint<'_>, style: &Style) -> Self {
        let color = |one| paint.color(one);
        let fill = style.fill.map(|fill| match fill {
            Fill::Solid(one) => Filling::Even(color(one)),
            Fill::Linear { degrees, from, to } => {
                Filling::Linear(degrees, [color(from), color(to)])
            }
            Fill::Radial { from, to } => Filling::Radial([color(from), color(to)]),
        });
        let shadow = style.shadow.and_then(|shadow| match shadow {
            Throws::Small => Some(CARD_SHADOW),
            Throws::Large => paint.menu.shadow,
        });
        Self {
            fill,
            border: style.border.map(color),
            radius: style.radius,
            shadow: shadow.map(|shadow| {
                let color = faded(shadow.color, paint.seen);
                BoxShadow::new(0.0, shadow.offset_y, shadow.blur, color)
            }),
        }
    }
}

/// What the builders of the toolkit take from this module. A trait, because
/// they share their methods by name only.
pub(super) trait Dressed: Sized {
    /// As the page has `of`, of which this is all there is.
    fn dressed(self, of: &Drawing<'_>) -> Self;
}

macro_rules! dressed {
    ($($builder:ty),* $(,)?) => {$(
        impl Dressed for $builder {
            fn dressed(mut self, of: &Drawing<'_>) -> Self {
                let look = &of.look;
                if let Some(place) = &of.weighed {
                    self = self.ref_element(place.clone());
                }
                self = match look.fill {
                    Some(Filling::Even(color)) => self.background(color),
                    Some(Filling::Linear(degrees, colors)) => {
                        self.background_gradient(Gradient::linear(degrees, colors))
                    }
                    Some(Filling::Radial(colors)) => {
                        self.background_gradient(Gradient::radial(colors))
                    }
                    None => self,
                };
                if let Some(border) = look.border {
                    self = self.border_inside(LINE, border);
                }
                if look.radius > 0.0 {
                    self = self.rounded(look.radius);
                }
                if let Some(shadow) = &look.shadow {
                    self = self.box_shadow(shadow.clone());
                }
                self
            }
        }
    )*};
}

dressed!(
    Button,
    Column,
    Rect,
    Row,
    ScrollHorizontal,
    ScrollVertical,
    Stack,
    Text
);
