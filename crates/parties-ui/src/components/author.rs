//! Who wrote a message, as the chat shows it: a member by a round picture, a
//! plugin by a square one and the word "Plugin" beside its name. Both are the
//! client's own signs, so whatever name and icon a plugin has, it is told from
//! a member.

use lurq::{
    app::{component::Component, ctx::Ctx},
    components::{Column, Rect, Row, Stack},
    core::Signal,
    layout::{Alignment, layout_kind::Justify},
    node::Element,
};

use super::{
    avatar::{AvatarLook, DIMMED, avatar, covering},
    control::Said,
    icon::{Icon, icon},
    surface::FILL,
    tokens,
};
use crate::{
    model::{AuthorPicture, Message, PluginPicture},
    msg,
    theme::{TextRole, Tokens, tokens::RADIUS_CHIP, typography::fixed},
};

/// Height of the mark beside the name of a plugin.
const MARK: f32 = 18.0;
/// Corners of the picture of a plugin in a line of text.
const RADIUS_SMALL: f32 = 4.0;

/// The picture of whoever wrote a message, `size` wide and high.
pub(crate) fn author_picture(tokens: &Tokens, picture: &AuthorPicture, size: f32) -> Element {
    match picture {
        AuthorPicture::Member(member) => avatar(tokens, member, AvatarLook::plain(size)).into(),
        AuthorPicture::Plugin(plugin) => Element::component::<PluginSquare>(SquareProps {
            plugin: plugin.clone(),
            size,
        }),
    }
}

/// Says of a message of a plugin who wrote it and when, to whoever does not see
/// the mark. One of a member has no name of its own: what is in it is read.
pub(crate) fn called_by_plugin(message: Column, entry: &Message) -> Column {
    if !entry.by_plugin() {
        return message;
    }
    let author = said_author(&entry.author, &entry.avatar);
    message.called(&msg::common_list_next(&author, &entry.time))
}

/// The name of an author where it is read out and not seen.
pub(crate) fn said_author(name: &str, picture: &AuthorPicture) -> String {
    if picture.is_plugin() {
        msg::chat_plugin_author(name)
    } else {
        name.to_owned()
    }
}

/// A line that has the name of an author in it.
pub(crate) trait Marked {
    /// Puts the word "Plugin" after the name if a plugin has it. The word never
    /// gives way, the name does, and it is no button.
    fn marked(self, tokens: &Tokens, by_plugin: bool) -> Self;

    /// The same on a phone, where the role of the mark in the window is larger
    /// than some of the names it stands beside.
    fn marked_on_phone(self, tokens: &Tokens, by_plugin: bool) -> Self;
}

impl Marked for Row {
    fn marked(self, tokens: &Tokens, by_plugin: bool) -> Self {
        with_mark(self, tokens, by_plugin.then_some(TextRole::Control))
    }

    fn marked_on_phone(self, tokens: &Tokens, by_plugin: bool) -> Self {
        with_mark(self, tokens, by_plugin.then_some(TextRole::Micro))
    }
}

/// `line` with the word in the role `word`, or as it is without one.
fn with_mark(line: Row, tokens: &Tokens, word: Option<TextRole>) -> Row {
    match word {
        Some(role) => line.child(plugin_mark(tokens, role)),
        None => line,
    }
}

fn plugin_mark(tokens: &Tokens, role: TextRole) -> Row {
    let word = fixed(role, tokens.text_secondary, msg::chat_plugin());
    Row::new()
        .class("plugin-mark")
        .height(MARK)
        .padding_horizontal(6.0)
        .align_items(Alignment::Center)
        .rounded(RADIUS_CHIP)
        .border_inside(1.0, tokens.menu.border_top)
        .child(word)
}

/// The picture of a plugin: its icon, and the symbol of plugins until the icon
/// is decoded, which one that cannot be read never is.
struct PluginSquare {
    /// Counted on when the pixels of the icon come: the symbol goes then.
    decoded: Signal<u64>,
}

#[derive(Clone, PartialEq)]
struct SquareProps {
    plugin: PluginPicture,
    size: f32,
}

impl Component for PluginSquare {
    type Props = SquareProps;

    fn create(ctx: &mut Ctx) -> Self {
        Self {
            decoded: ctx.signal(0),
        }
    }

    fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
        let tokens = tokens(ctx);
        let SquareProps { plugin, size } = ctx.props::<SquareProps>().clone();
        let _decoded = self.decoded.get();
        let radius = if size > 16.0 {
            RADIUS_CHIP
        } else {
            RADIUS_SMALL
        };
        let square = Stack::new()
            .class("plugin-picture")
            .size(size, size)
            .rounded(radius)
            .clip();
        let square = if plugin.is_gone {
            square.class("dim").opacity(DIMMED)
        } else {
            square
        };
        let line = Rect::new(FILL, FILL)
            .absolute(0.0, 0.0, size, size)
            .rounded(radius)
            .border_inside(1.0, tokens.menu.border_top)
            .pointer_events_none();
        let Some(file) = &plugin.icon else {
            return square.child(symbol(&tokens, size)).child(line);
        };
        let decoded = self.decoded.clone();
        let file = covering(file, size)
            .key(file.key.to_string())
            .on_load(move || decoded.set(decoded.get_untracked().wrapping_add(1)));
        let square = if file.pixels().is_none() {
            square.child(symbol(&tokens, size))
        } else {
            square
        };
        square.child(file).child(line)
    }
}

/// What stands for a plugin without an icon.
fn symbol(tokens: &Tokens, size: f32) -> Row {
    let glyph = if size <= 16.0 {
        11.0
    } else if size <= 28.0 {
        16.0
    } else {
        20.0
    };
    Row::new()
        .class("plugin-symbol")
        .size(size, size)
        .align_items(Alignment::Center)
        .justify(Justify::Center)
        .background(tokens.control.fill)
        .child(icon(Icon::Puzzle, glyph, tokens.text_secondary))
}
