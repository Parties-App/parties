//! From the words of `client.wit` to our own and back.

use parties_plugin_api::page::{
    Action, Align, Axis, Button, Clock, Color, Curve, Element, Entrance, Fill, Justify, Label,
    Length, Link, Motion, Node, Picture, Placement, Progress, ProgressValue, Scroll, Shadow, Shape,
    Sides, Size, Slider, Style, TextAlign, TextField, TextRole, ThemeColor, Toggle, Weight,
};

use super::desk::{Context, Input, Member};
use crate::bindings::client as wit;
use crate::bindings::client::parties::plugin::ui;
use crate::bindings::types;
use crate::texts::{wire_text, wire_timed};

pub(super) fn input(input: Input) -> wit::Input {
    match input {
        Input::Context(context) => wit::Input::Context(self::context(context)),
        Input::Message(data) => wit::Input::Message(data),
        Input::Members(members) => wit::Input::Members(members.into_iter().map(member).collect()),
        Input::Tick => wit::Input::Tick,
        Input::Room => wit::Input::Room,
        Input::Action(action) => match action {
            Action::Pressed(key) => wit::Input::Pressed(key),
            Action::Typed(key, text) => wit::Input::Typed((key, text)),
            Action::Entered(key, text) => wit::Input::Entered((key, text)),
            Action::Moved(key, value) => wit::Input::Moved((key, value)),
            Action::Toggled(key, on) => wit::Input::Toggled((key, on)),
            Action::MovedTo(key, before) => wit::Input::MovedTo((key, before)),
        },
    }
}

fn context(context: Context) -> wit::Context {
    let Size { width, height } = context.place;
    wit::Context {
        me: member(context.me),
        place: ui::Size { width, height },
        touch: context.touch,
        dark: context.dark,
        still: context.still,
        seen: context.seen,
        language: context.language,
    }
}

fn member(member: Member) -> types::Member {
    types::Member {
        id: member.id,
        name: member.name,
    }
}

pub(super) fn node(node: ui::Node) -> Node {
    Node {
        key: node.key,
        name: node.name.map(wire_text),
        element: element(node.element),
        style: style(node.style),
        children: node.children,
    }
}

fn element(element: ui::Element) -> Element {
    match element {
        ui::Element::Row => Element::Row,
        ui::Element::Column => Element::Column,
        ui::Element::Stack => Element::Stack,
        ui::Element::Scene(ui::Size { width, height }) => Element::Scene(Size { width, height }),
        ui::Element::Scroll(scroll) => Element::Scroll(Scroll {
            axis: match scroll.axis {
                ui::Axis::Horizontal => Axis::Horizontal,
                ui::Axis::Vertical => Axis::Vertical,
            },
            movable: scroll.movable,
        }),
        ui::Element::Text(label) => Element::Text(Label {
            text: wire_text(label.text),
            role: role(label.role),
            lines: label.lines,
            align: match label.align {
                ui::TextAlign::Start => TextAlign::Start,
                ui::TextAlign::Center => TextAlign::Center,
                ui::TextAlign::End => TextAlign::End,
            },
            said: label.said,
        }),
        ui::Element::Image(shown) => Element::Image(picture(shown)),
        ui::Element::Icon(name) => Element::Icon(name),
        ui::Element::Avatar(member) => Element::Avatar(member),
        ui::Element::Button(button) => Element::Button(Button {
            label: wire_text(button.label),
            icon: button.icon,
            face: button.face.map(picture),
            bare: button.bare,
            weight: match button.weight {
                ui::Weight::Primary => Weight::Primary,
                ui::Weight::Normal => Weight::Normal,
                ui::Weight::Quiet => Weight::Quiet,
                ui::Weight::Danger => Weight::Danger,
            },
            enabled: button.enabled,
        }),
        ui::Element::TextField(field) => Element::TextField(TextField {
            label: wire_text(field.label),
            value: field.value,
            most: field.most,
            icon: field.icon,
            clear: field.clear,
        }),
        ui::Element::Slider(slider) => Element::Slider(Slider {
            label: wire_text(slider.label),
            value: slider.value,
            least: slider.least,
            most: slider.most,
            step: slider.step,
            enabled: slider.enabled,
        }),
        ui::Element::Toggle(toggle) => Element::Toggle(Toggle {
            label: wire_text(toggle.label),
            on: toggle.on,
            enabled: toggle.enabled,
        }),
        ui::Element::Progress(progress) => Element::Progress(Progress {
            label: wire_text(progress.label),
            shape: match progress.shape {
                ui::Shape::Bar => Shape::Bar,
                ui::Shape::Ring => Shape::Ring,
            },
            value: match progress.value {
                ui::ProgressValue::Fixed(value) => ProgressValue::Fixed(value),
                ui::ProgressValue::Timed(timed) => ProgressValue::Timed(wire_timed(&timed)),
                ui::ProgressValue::Left(timed) => ProgressValue::Left(wire_timed(&timed)),
            },
        }),
        ui::Element::Clock(clock) => Element::Clock(Clock {
            target_ms: clock.target_ms,
            up: clock.up,
            role: role(clock.role),
        }),
        ui::Element::Link(link) => Element::Link(Link {
            label: wire_text(link.label),
            url: link.url,
            role: role(link.role),
        }),
        ui::Element::Divider => Element::Divider,
    }
}

fn picture(picture: ui::Picture) -> Picture {
    match picture {
        ui::Picture::Packed(name) => Picture::Packed(name),
        ui::Picture::Given(name) => Picture::Given(name),
    }
}

fn role(role: ui::TextRole) -> TextRole {
    match role {
        ui::TextRole::Title => TextRole::Title,
        ui::TextRole::Heading => TextRole::Heading,
        ui::TextRole::Body => TextRole::Body,
        ui::TextRole::Caption => TextRole::Caption,
        ui::TextRole::Number => TextRole::Number,
        ui::TextRole::Label => TextRole::Label,
        ui::TextRole::Detail => TextRole::Detail,
        ui::TextRole::Strong => TextRole::Strong,
    }
}

fn style(style: ui::Style) -> Style {
    let (top, right, bottom, left) = style.padding;
    Style {
        width: length(style.width),
        height: length(style.height),
        gap: style.gap,
        padding: Sides {
            top,
            right,
            bottom,
            left,
        },
        align: match style.align {
            ui::Align::Start => Align::Start,
            ui::Align::Center => Align::Center,
            ui::Align::End => Align::End,
            ui::Align::Stretch => Align::Stretch,
        },
        justify: match style.justify {
            ui::Justify::Start => Justify::Start,
            ui::Justify::Center => Justify::Center,
            ui::Justify::End => Justify::End,
            ui::Justify::Between => Justify::Between,
        },
        fill: style.fill.map(|fill| match fill {
            ui::Fill::Solid(only) => Fill::Solid(color(only)),
            ui::Fill::Linear((degrees, from, to)) => Fill::Linear {
                degrees,
                from: color(from),
                to: color(to),
            },
            ui::Fill::Radial((from, to)) => Fill::Radial {
                from: color(from),
                to: color(to),
            },
        }),
        ink: style.ink.map(color),
        border: style.border.map(color),
        radius: style.radius,
        shadow: style.shadow.map(|shadow| match shadow {
            ui::Shadow::Small => Shadow::Small,
            ui::Shadow::Large => Shadow::Large,
        }),
        opacity: style.opacity,
        place: style.place.map(place),
        motion: style.motion.map(|motion| Motion {
            ms: motion.ms,
            delay_ms: motion.delay_ms,
            curve: match motion.curve {
                ui::Curve::Linear => Curve::Linear,
                ui::Curve::Smooth => Curve::Smooth,
                ui::Curve::Settle => Curve::Settle,
            },
        }),
        entrance: style.entrance.map(|entrance| Entrance {
            place: entrance.place.map(place),
            opacity: entrance.opacity,
        }),
    }
}

fn length(length: ui::Length) -> Length {
    match length {
        ui::Length::Content => Length::Content,
        ui::Length::Share(share) => Length::Share(share),
        ui::Length::Pixels(pixels) => Length::Pixels(pixels),
    }
}

fn color(color: ui::Color) -> Color {
    match color {
        ui::Color::Rgba((red, green, blue, seen)) => Color::Rgba([red, green, blue, seen]),
        ui::Color::Theme(theme) => Color::Theme(match theme {
            ui::ThemeColor::Surface => ThemeColor::Surface,
            ui::ThemeColor::Raised => ThemeColor::Raised,
            ui::ThemeColor::Line => ThemeColor::Line,
            ui::ThemeColor::Ink => ThemeColor::Ink,
            ui::ThemeColor::QuietInk => ThemeColor::QuietInk,
            ui::ThemeColor::Accent => ThemeColor::Accent,
            ui::ThemeColor::Good => ThemeColor::Good,
            ui::ThemeColor::Warning => ThemeColor::Warning,
            ui::ThemeColor::Danger => ThemeColor::Danger,
        }),
    }
}

fn place(place: ui::Place) -> Placement {
    Placement {
        x: place.x,
        y: place.y,
        degrees: place.degrees,
        scale: place.scale,
        above: place.above,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_number_of_a_style_stays_what_it_was() {
        let place = |x: f32| ui::Place {
            x,
            y: x + 1.0,
            degrees: x + 2.0,
            scale: x + 3.0,
            above: 5,
        };
        let color = |red: u8| ui::Color::Rgba((red, red + 1, red + 2, red + 3));
        let given = ui::Style {
            width: ui::Length::Share(1.0),
            height: ui::Length::Pixels(2.0),
            gap: 3.0,
            padding: (4.0, 4.25, 4.5, 4.75),
            align: ui::Align::End,
            justify: ui::Justify::Between,
            fill: Some(ui::Fill::Linear((5.0, color(10), color(20)))),
            ink: Some(color(30)),
            border: Some(color(40)),
            radius: 6.0,
            shadow: Some(ui::Shadow::Small),
            opacity: 0.5,
            place: Some(place(100.0)),
            motion: Some(ui::Motion {
                ms: 7,
                delay_ms: 8,
                curve: ui::Curve::Settle,
            }),
            entrance: Some(ui::Entrance {
                place: Some(place(200.0)),
                opacity: 0.25,
            }),
        };
        let place = |x: f32| Placement {
            x,
            y: x + 1.0,
            degrees: x + 2.0,
            scale: x + 3.0,
            above: 5,
        };
        let color = |red: u8| Color::Rgba([red, red + 1, red + 2, red + 3]);
        let expected = Style {
            width: Length::Share(1.0),
            height: Length::Pixels(2.0),
            gap: 3.0,
            padding: Sides {
                top: 4.0,
                right: 4.25,
                bottom: 4.5,
                left: 4.75,
            },
            align: Align::End,
            justify: Justify::Between,
            fill: Some(Fill::Linear {
                degrees: 5.0,
                from: color(10),
                to: color(20),
            }),
            ink: Some(color(30)),
            border: Some(color(40)),
            radius: 6.0,
            shadow: Some(Shadow::Small),
            opacity: 0.5,
            place: Some(place(100.0)),
            motion: Some(Motion {
                ms: 7,
                delay_ms: 8,
                curve: Curve::Settle,
            }),
            entrance: Some(Entrance {
                place: Some(place(200.0)),
                opacity: 0.25,
            }),
        };
        assert_eq!(style(given), expected);
    }
}
