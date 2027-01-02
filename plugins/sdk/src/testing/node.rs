//! From the page of a plugin to the one a client checks. The two are the same
//! interface seen from both sides, so nothing is decided here: a word that is
//! new in `client.wit` does not compile until it is here too.

use parties_plugin_api::page as api;
use parties_proto::v2::{self, plugin_argument, plugin_text::Kind};

use crate::text::{ArgumentValue, MomentPart, Text, Timed};
use crate::wit::client::parties::plugin::ui;

/// The page a client would show, or why it shows none.
pub(crate) fn checked(nodes: Vec<ui::Node>) -> Result<api::Page, api::PageFault> {
    api::Page::check(nodes.into_iter().map(node).collect())
}

/// A choice that is called the same on both sides.
macro_rules! same {
    ($value:expr, $kind:ident { $($name:ident)* }) => {
        match $value {
            $(ui::$kind::$name => api::$kind::$name,)*
        }
    };
}

fn node(node: ui::Node) -> api::Node {
    api::Node {
        key: node.key,
        name: node.name.map(text),
        element: element(node.element),
        style: style(node.style),
        children: node.children,
    }
}

fn element(element: ui::Element) -> api::Element {
    match element {
        ui::Element::Row => api::Element::Row,
        ui::Element::Column => api::Element::Column,
        ui::Element::Stack => api::Element::Stack,
        ui::Element::Scene(size) => api::Element::Scene(api::Size {
            width: size.width,
            height: size.height,
        }),
        ui::Element::Scroll(scroll) => api::Element::Scroll(api::Scroll {
            axis: same!(scroll.axis, Axis { Horizontal Vertical }),
            movable: scroll.movable,
        }),
        ui::Element::Text(label) => api::Element::Text(api::Label {
            text: text(label.text),
            role: role(label.role),
            lines: label.lines,
            align: same!(label.align, TextAlign { Start Center End }),
            said: label.said,
        }),
        ui::Element::Image(shown) => api::Element::Image(picture(shown)),
        ui::Element::Icon(name) => api::Element::Icon(name),
        ui::Element::Avatar(member) => api::Element::Avatar(member),
        ui::Element::Button(button) => api::Element::Button(api::Button {
            label: text(button.label),
            icon: button.icon,
            face: button.face.map(picture),
            bare: button.bare,
            weight: same!(button.weight, Weight { Primary Normal Quiet Danger }),
            enabled: button.enabled,
        }),
        ui::Element::TextField(field) => api::Element::TextField(api::TextField {
            label: text(field.label),
            value: field.value,
            most: field.most,
            icon: field.icon,
            clear: field.clear,
        }),
        ui::Element::Slider(slider) => api::Element::Slider(api::Slider {
            label: text(slider.label),
            value: slider.value,
            least: slider.least,
            most: slider.most,
            step: slider.step,
            enabled: slider.enabled,
        }),
        ui::Element::Toggle(toggle) => api::Element::Toggle(api::Toggle {
            label: text(toggle.label),
            on: toggle.on,
            enabled: toggle.enabled,
        }),
        ui::Element::Progress(progress) => api::Element::Progress(api::Progress {
            label: text(progress.label),
            shape: same!(progress.shape, Shape { Bar Ring }),
            value: match progress.value {
                ui::ProgressValue::Fixed(share) => api::ProgressValue::Fixed(share),
                ui::ProgressValue::Timed(time) => api::ProgressValue::Timed(timed(&time)),
                ui::ProgressValue::Left(time) => api::ProgressValue::Left(timed(&time)),
            },
        }),
        ui::Element::Clock(clock) => api::Element::Clock(api::Clock {
            target_ms: clock.target_ms,
            up: clock.up,
            role: role(clock.role),
        }),
        ui::Element::Link(link) => api::Element::Link(api::Link {
            label: text(link.label),
            url: link.url,
            role: role(link.role),
        }),
        ui::Element::Divider => api::Element::Divider,
    }
}

fn picture(picture: ui::Picture) -> api::Picture {
    match picture {
        ui::Picture::Packed(name) => api::Picture::Packed(name),
        ui::Picture::Given(name) => api::Picture::Given(name),
    }
}

fn role(role: ui::TextRole) -> api::TextRole {
    same!(role, TextRole { Title Heading Body Caption Number Label Detail Strong })
}

fn style(style: ui::Style) -> api::Style {
    let (top, right, bottom, left) = style.padding;
    api::Style {
        width: length(style.width),
        height: length(style.height),
        gap: style.gap,
        padding: api::Sides {
            top,
            right,
            bottom,
            left,
        },
        align: same!(style.align, Align { Start Center End Stretch }),
        justify: same!(style.justify, Justify { Start Center End Between }),
        fill: style.fill.map(|fill| match fill {
            ui::Fill::Solid(only) => api::Fill::Solid(color(only)),
            ui::Fill::Linear((degrees, from, to)) => api::Fill::Linear {
                degrees,
                from: color(from),
                to: color(to),
            },
            ui::Fill::Radial((from, to)) => api::Fill::Radial {
                from: color(from),
                to: color(to),
            },
        }),
        ink: style.ink.map(color),
        border: style.border.map(color),
        radius: style.radius,
        shadow: style
            .shadow
            .map(|shadow| same!(shadow, Shadow { Small Large })),
        opacity: style.opacity,
        place: style.place.map(place),
        motion: style.motion.map(|motion| api::Motion {
            ms: motion.ms,
            delay_ms: motion.delay_ms,
            curve: same!(motion.curve, Curve { Linear Smooth Settle }),
        }),
        entrance: style.entrance.map(|entrance| api::Entrance {
            place: entrance.place.map(place),
            opacity: entrance.opacity,
        }),
    }
}

fn length(length: ui::Length) -> api::Length {
    match length {
        ui::Length::Content => api::Length::Content,
        ui::Length::Share(share) => api::Length::Share(share),
        ui::Length::Pixels(pixels) => api::Length::Pixels(pixels),
    }
}

fn color(color: ui::Color) -> api::Color {
    match color {
        ui::Color::Rgba((red, green, blue, alpha)) => api::Color::Rgba([red, green, blue, alpha]),
        ui::Color::Theme(theme) => api::Color::Theme(same!(
            theme,
            ThemeColor { Surface Raised Line Ink QuietInk Accent Good Warning Danger }
        )),
    }
}

fn place(place: ui::Place) -> api::Placement {
    api::Placement {
        x: place.x,
        y: place.y,
        degrees: place.degrees,
        scale: place.scale,
        above: place.above,
    }
}

pub(super) fn timed(time: &Timed) -> api::Timed {
    api::Timed {
        start_ms: time.start_ms,
        end_ms: time.end_ms,
        paused_at_ms: time.paused_at_ms,
    }
}

pub(super) fn text(text: Text) -> api::Text {
    let kind = match text {
        Text::Plain(text) => Kind::Plain(text),
        Text::Message(message) => {
            let arguments = message.arguments.into_iter();
            let arguments = arguments.map(|argument| v2::PluginArgument {
                name: argument.name,
                value: Some(value(argument.value)),
            });
            Kind::Message(v2::PluginMessage {
                id: message.id,
                arguments: arguments.collect(),
            })
        }
    };
    api::Text { kind: Some(kind) }
}

fn value(value: ArgumentValue) -> plugin_argument::Value {
    match value {
        ArgumentValue::Text(text) => plugin_argument::Value::Text(text),
        ArgumentValue::Number(number) => plugin_argument::Value::Number(number),
        ArgumentValue::Member(member) => plugin_argument::Value::MemberId(member),
        ArgumentValue::Moment(moment) => {
            let part = match moment.part {
                MomentPart::Time => v2::PluginMomentPart::Time,
                MomentPart::Day => v2::PluginMomentPart::Day,
                MomentPart::DayAndTime => v2::PluginMomentPart::DayAndTime,
            };
            plugin_argument::Value::Moment(v2::PluginMoment {
                at_ms: moment.at_ms,
                part: part.into(),
            })
        }
    }
}
