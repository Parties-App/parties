//! The colours of a page, and what is around and behind its nodes.

use lurq::{
    components::{Button, Column, Rect, Row, ScrollHorizontal, ScrollVertical, Stack, Text},
    node::{BoxShadow, Gradient, color::Color as Drawn},
};
use parties_plugin_api::page::{Color, Fill, Style, TextRole as Role, ThemeColor};

use crate::theme::{TextRole, Tokens};

/// Each word of a page for a colour is one of the client's, so that it follows
/// the light the user chose.
pub(super) fn color(tokens: &Tokens, color: Color) -> Drawn {
    match color {
        Color::Rgba([red, green, blue, seen]) => Drawn::new(red, green, blue, seen),
        Color::Theme(ThemeColor::Surface) => tokens.ground(),
        Color::Theme(ThemeColor::Raised) => tokens.block.fill,
        Color::Theme(ThemeColor::Line) => tokens.divider,
        Color::Theme(ThemeColor::Ink) => tokens.text,
        Color::Theme(ThemeColor::QuietInk) => tokens.text_secondary,
        Color::Theme(ThemeColor::Accent) => tokens.accent,
        Color::Theme(ThemeColor::Good) => tokens.online,
        Color::Theme(ThemeColor::Warning) => tokens.idle,
        Color::Theme(ThemeColor::Danger) => tokens.danger_label,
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
pub(super) fn ink_of(tokens: &Tokens, style: &Style, role: Role) -> Drawn {
    match (style.ink, role) {
        (Some(ink), _) => color(tokens, ink),
        (None, Role::Caption | Role::Detail) => tokens.text_secondary,
        (None, _) => tokens.text,
    }
}

/// What is behind a node and around it.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Look {
    pub fill: Option<Filling>,
    pub border: Option<Drawn>,
    pub radius: f32,
    pub shadow: Option<BoxShadow>,
    pub opacity: Option<f32>,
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
    pub fn of(tokens: &Tokens, style: &Style, opacity: f32) -> Self {
        let color = |one| color(tokens, one);
        let fill = style.fill.map(|fill| match fill {
            Fill::Solid(one) => Filling::Even(color(one)),
            Fill::Linear { degrees, from, to } => {
                Filling::Linear(degrees, [color(from), color(to)])
            }
            Fill::Radial { from, to } => Filling::Radial([color(from), color(to)]),
        });
        let shadow = tokens.menu.shadow.filter(|_| style.shadow);
        Self {
            fill,
            border: style.border.map(color),
            radius: style.radius,
            shadow: shadow
                .map(|shadow| BoxShadow::new(0.0, shadow.offset_y, shadow.blur, shadow.color)),
            opacity: (opacity < 1.0).then_some(opacity),
        }
    }
}

/// What the builders of the toolkit take from this module. A trait, because
/// they share their methods by name only.
pub(super) trait Dressed: Sized {
    fn dressed(self, look: &Look) -> Self;
}

macro_rules! dressed {
    ($($builder:ty),* $(,)?) => {$(
        impl Dressed for $builder {
            fn dressed(mut self, look: &Look) -> Self {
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
                    self = self.border_inside(1.0, border);
                }
                if look.radius > 0.0 {
                    self = self.rounded(look.radius);
                }
                if let Some(shadow) = &look.shadow {
                    self = self.box_shadow(shadow.clone());
                }
                if let Some(opacity) = look.opacity {
                    self = self.opacity(opacity);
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
