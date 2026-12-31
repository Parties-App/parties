//! One node of a page as a component of its own, known by its key. It hears
//! when it changes and when what lies in it comes, goes or moves, and of
//! nothing else: so a new page draws what differs and keeps the rest.

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU64, Ordering},
};

use lurq::{
    app::{component::Component, ctx::Ctx},
    components::{Rect, Row, Stack},
    core::{ElementRef, Signal},
    layout::{StackAlignment, text_style::TextAlign as Drawn},
    node::{BackgroundSize, Element as Built},
};
use parties_plugin_api::page::{
    Clock, Element, Label, Length, Node, Picture, Progress, Shape, TextAlign, TextRole as Role,
};

use super::{
    board::{PageBoard, Seen, locked},
    focus::Heir,
    holders,
    look::{Dressed, Look, color, ink_of, role},
    moving::{seconds_of, share_of, written},
    pictures::{PixelSize, Pixels, Wish},
    place::{Placed, Side, Sides, Stand, sides},
    symbols::symbol,
    used,
};
use crate::{
    components::{
        avatar::{AvatarLook, avatar},
        control::{Role as Is, Said},
        icon::icon,
        surface::FILL,
        tokens,
    },
    model::Avatar,
    theme::{
        Tokens,
        typography::{figures, paragraph, text},
    },
};

/// A symbol whose node does not say how large it is.
pub(super) const ICON: f32 = 16.0;
/// The picture of a member whose node does not say so.
const AVATAR: f32 = 32.0;

/// Which node, and how it lies in what holds it.
#[derive(Clone, PartialEq)]
pub(super) struct NodeProps {
    pub board: PageBoard,
    pub key: Arc<str>,
    pub stand: Stand,
}

pub(super) struct NodeView {
    /// Tells what this shows, and when it moves, from what others do.
    number: u64,
    /// Where it is drawn, for a picture and a bar.
    place: ElementRef,
    size: Arc<Mutex<Option<PixelSize>>>,
    /// Counts how often it is to be drawn anew though no page said so.
    again: Signal<u32>,
    /// The pointer or the keyboard is on it.
    pub lit: Signal<bool>,
    board: PageBoard,
}

/// What a node is drawn from.
pub(super) struct Drawing<'a> {
    pub tokens: &'a Tokens,
    pub board: &'a PageBoard,
    pub key: &'a Arc<str>,
    pub seen: &'a Seen,
    pub node: &'a Node,
    pub sides: Sides,
    pub look: Look,
}

impl Component for NodeView {
    type Props = NodeProps;

    fn create(ctx: &mut Ctx) -> Self {
        static NUMBERS: AtomicU64 = AtomicU64::new(0);
        Self {
            number: NUMBERS.fetch_add(1, Ordering::Relaxed),
            place: ElementRef::new(),
            size: Arc::default(),
            again: ctx.signal(0),
            lit: ctx.signal(false),
            board: ctx.props::<NodeProps>().board.clone(),
        }
    }

    fn render(&self, ctx: &mut Ctx) -> impl Into<Built> {
        let tokens = tokens(ctx);
        let NodeProps { board, key, stand } = ctx.props::<NodeProps>().clone();
        self.again.get();
        let Some(seen) = board.node(&key) else {
            // Its page went before what held it was drawn anew.
            return Built::from(Stack::new().size(0.0, 0.0));
        };
        let node = seen.node();
        let of = Drawing {
            tokens: &tokens,
            board: &board,
            key: &key,
            seen: &seen,
            node,
            sides: sides(node, stand),
            look: Look::of(&tokens, &node.style, seen.opacity()),
        };
        let is_bar =
            matches!(&node.element, Element::Progress(progress) if progress.shape == Shape::Bar);
        if is_bar || node.element.picture().is_some() {
            self.watch(ctx);
        }
        if node.element.picture().is_none() {
            board.wishes_none(self.number);
        }
        if !is_bar && !matches!(node.element, Element::Clock(_)) {
            board.board().beats.due(self.number, None, &self.again);
        }
        match &node.element {
            Element::Row => holders::row(&of),
            Element::Column => holders::column(&of),
            Element::Stack => holders::stack(&of),
            Element::Scroll(scroll) => holders::scroll(&of, *scroll),
            Element::Text(label) => words(&of, label),
            Element::Image(picture) => self.image(&of, picture),
            Element::Icon(name) => sign(&of, name),
            Element::Avatar(member) => face(&of, *member),
            Element::Button(button) => {
                self.takes_focus(ctx, &of);
                used::button(self, &of, button)
            }
            Element::Link(link) => {
                self.takes_focus(ctx, &of);
                used::link(self, &of, link)
            }
            Element::Progress(progress) if is_bar => self.bar(&of, progress),
            Element::Clock(clock) => self.clock(&of, clock),
            Element::Divider => divider(&of),
            Element::Scene(_)
            | Element::TextField(_)
            | Element::Slider(_)
            | Element::Toggle(_)
            | Element::Progress(_) => absent(&of),
        }
    }

    fn on_unmounted(&self) {
        self.board.wishes_none(self.number);
        self.board.board().beats.due(self.number, None, &self.again);
    }
}

/// What the window knows a node by. The keys are words of the plugin, and must not
/// be taken for something of the client's.
pub(super) fn id_of(key: &str) -> String {
    format!("page:{key}")
}

/// What the client does not draw yet: its place is there, with the look the
/// page gave it, and nothing in it.
fn absent(of: &Drawing<'_>) -> Built {
    Stack::new()
        .class("absent")
        .sized(of.sides)
        .dressed(&of.look)
        .into()
}

fn words(of: &Drawing<'_>, label: &Label) -> Built {
    let ink = ink_of(of.tokens, &of.node.style, label.role);
    let drawn = match label.lines {
        1 => text(role(label.role), ink, of.seen.text()),
        0 => paragraph(role(label.role), ink, of.seen.text()),
        lines => paragraph(role(label.role), ink, of.seen.text()).max_lines(lines.into()),
    };
    let drawn = match label.role {
        Role::Number => figures(drawn),
        _ => drawn,
    };
    let drawn = drawn.text_align(match label.align {
        TextAlign::Start => Drawn::Start,
        TextAlign::Center => Drawn::Center,
        TextAlign::End => Drawn::End,
    });
    drawn
        .padding_custom(holders::padding(&of.node.style))
        .sized(of.sides)
        .dressed(&of.look)
        .into()
}

fn sign(of: &Drawing<'_>, name: &str) -> Built {
    let ink = of
        .node
        .style
        .ink
        .map_or(of.tokens.text, |ink| color(of.tokens, ink));
    let drawn = symbol(name).map(|one| icon(one, square(of.node, ICON), ink));
    let place = in_the_middle(of).with_children(drawn);
    named(place, of).into()
}

fn face(of: &Drawing<'_>, member: u64) -> Built {
    let person = of.seen.shown.people.get(&member);
    let nobody = Avatar::monogram("");
    let shown = person.map_or(&nobody, |person| &person.avatar);
    let look = AvatarLook::plain(square(of.node, AVATAR))
        .speaking(of.seen.shown.speaking.contains(&member));
    let place = in_the_middle(of).child(avatar(of.tokens, shown, look));
    let is_quiet = of.node.name.is_some();
    match person.filter(|_| !is_quiet) {
        Some(person) => place.role(Is::Image).called(&person.name).into(),
        None => named(place, of).into(),
    }
}

/// How wide and high something round or square is: as its node says, by the
/// shorter side if it says both.
fn square(node: &Node, own: f32) -> f32 {
    let sides = [node.style.width, node.style.height];
    let said = sides.into_iter().filter_map(|side| match side {
        Length::Pixels(pixels) => Some(pixels),
        Length::Content | Length::Share(_) => None,
    });
    said.reduce(f32::min).unwrap_or(own)
}

fn in_the_middle(of: &Drawing<'_>) -> Stack {
    Stack::new()
        .stack_align(StackAlignment::Center)
        .overflow_visible()
        .padding_custom(holders::padding(&of.node.style))
        .sized(of.sides)
        .dressed(&of.look)
}

/// A picture with a name is one for who does not see it as well.
fn named(place: Stack, of: &Drawing<'_>) -> Stack {
    match of.seen.name() {
        Some(name) => place.role(Is::Image).called(name),
        None => place,
    }
}

fn divider(of: &Drawing<'_>) -> Built {
    let ink = of
        .node
        .style
        .ink
        .map_or(of.tokens.divider, |ink| color(of.tokens, ink));
    Stack::new()
        .background(ink)
        .sized(of.sides)
        .dressed(&of.look)
        .into()
}

impl NodeView {
    /// Hears how large its place is in pixels of the screen, which a picture
    /// is made for and a bar moves by.
    fn watch(&self, ctx: &Ctx) {
        let scale = ctx.window().info().scale_factor;
        let (size, again) = (Arc::clone(&self.size), self.again.clone());
        let hear = move |width: f32, height: f32| {
            let pixels = |side: f32| (side * scale).ceil().max(0.0) as u32;
            let now = Some((pixels(width), pixels(height)));
            std::mem::replace(&mut *locked(&size), now) != now
        };
        let is_laid_out = locked(&self.size).is_some();
        if is_laid_out {
            // The screen may be another one.
            hear(self.place.width(), self.place.height());
        }
        self.place.observe_rect(move |rect| {
            if hear(rect.width, rect.height) {
                again.update(|count| *count = count.wrapping_add(1));
            }
        });
    }

    /// Takes the focus of what is gone, if it is to have that.
    fn takes_focus(&self, ctx: &Ctx, of: &Drawing<'_>) {
        let me = Heir::Node(Arc::clone(of.key));
        if of.board.board().focus.goes_to(&me) {
            ctx.focus(&self.place);
        }
    }

    pub fn place(&self) -> ElementRef {
        self.place.clone()
    }

    fn known_size(&self) -> Option<PixelSize> {
        *locked(&self.size)
    }

    /// The pixels of `picture` for the place this has.
    pub fn pixels(&self, of: &Drawing<'_>, picture: &Picture) -> Pixels {
        let size = self.known_size();
        if let Some(size) = size.filter(|(width, height)| *width > 0 && *height > 0) {
            of.board.wishes(Wish {
                of: self.number,
                picture: picture.clone(),
                size,
            });
        }
        of.board.pixels(picture, size)
    }

    fn image(&self, of: &Drawing<'_>, picture: &Picture) -> Built {
        let own = of.board.size_of(picture).unwrap_or_default();
        let sides = proportioned(of.sides, own);
        let place = Stack::new().sized(sides).dressed(&of.look);
        let place = named(place.ref_element(self.place()), of);
        covered(place, of.tokens, self.pixels(of, picture)).into()
    }

    fn bar(&self, of: &Drawing<'_>, progress: &Progress) -> Built {
        let length = self.known_size().map_or(0, |(width, _)| width) as f32;
        let now = share_of(&progress.value, of.board.now_ms(), length);
        let until = match now {
            Some(now) => now.until_ms,
            // As soon as the time is known.
            None => Some(0),
        };
        of.board.board().beats.due(self.number, until, &self.again);
        let share = now.map_or(0.0, |now| now.is);
        let ink = of
            .node
            .style
            .ink
            .map_or(of.tokens.accent, |ink| color(of.tokens, ink));
        let track = Row::new()
            .ref_element(self.place())
            .background(of.tokens.switch_track)
            .rounded(ROUND)
            .clip()
            .sized(of.sides)
            .dressed(&of.look)
            .role(Is::Status)
            .called(of.seen.name().unwrap_or_else(|| of.seen.text()));
        let full = lurq::node::dimension::Dimension::Pct(share * 100.0);
        track
            .child(Rect::new(full, FILL).background(ink).rounded(ROUND))
            .into()
    }

    fn clock(&self, of: &Drawing<'_>, clock: &Clock) -> Built {
        let now = of.board.now_ms().map(|now| seconds_of(clock, now));
        let until = now.map_or(Some(0), |now| now.until_ms);
        of.board.board().beats.due(self.number, until, &self.again);
        // Nothing is shown of a time that is not known.
        let time = now.map(|now| written(now.is)).unwrap_or_default();
        let ink = ink_of(of.tokens, &of.node.style, clock.role);
        figures(text(role(clock.role), ink, &time))
            .padding_custom(holders::padding(&of.node.style))
            .sized(of.sides)
            .dressed(&of.look)
            .into()
    }
}

/// Rounds the ends of anything that is as low as a bar.
const ROUND: f32 = 999.0;

/// `place` with a picture over all of it; grey while its pixels are to come.
pub(super) fn covered<P: Covered>(place: P, tokens: &Tokens, pixels: Pixels) -> P {
    match pixels {
        Pixels::Nothing => place,
        Pixels::Later => place.grey(tokens),
        Pixels::Here(pixels) => place.showing(pixels),
    }
}

/// What can be filled with a picture. A trait, because the builders of the
/// toolkit share their methods by name only.
pub(super) trait Covered: Sized {
    fn grey(self, tokens: &Tokens) -> Self;
    fn showing(self, pixels: lurq::images::ImageData) -> Self;
}

macro_rules! covered {
    ($($builder:ty),* $(,)?) => {$(
        impl Covered for $builder {
            fn grey(self, tokens: &Tokens) -> Self {
                self.background(tokens.block.fill)
            }

            fn showing(self, pixels: lurq::images::ImageData) -> Self {
                self.background_image(pixels).background_size(BackgroundSize::Cover)
            }
        }
    )*};
}

covered!(lurq::components::Button, Stack);

/// The sides of a picture whose file has the size `own`: a side the page
/// leaves open is as long as it is there, or follows from the other one.
fn proportioned(mut sides: Sides, own: PixelSize) -> Sides {
    let (width, height) = (own.0 as f32, own.1 as f32);
    let by = |other: f32, side: f32, of: f32| if of > 0.0 { other * side / of } else { 0.0 };
    (sides.width, sides.height) = match (sides.width, sides.height) {
        (Side::Own, Side::Own) => (Side::Pixels(width), Side::Pixels(height)),
        (Side::Own, Side::Pixels(said)) => (Side::Pixels(by(said, width, height)), sides.height),
        (Side::Pixels(said), Side::Own) => (sides.width, Side::Pixels(by(said, height, width))),
        // The other is as long as what holds the picture makes it.
        (Side::Own, other) => (Side::Pixels(width), other),
        (other, Side::Own) => (other, Side::Pixels(height)),
        both => both,
    };
    sides
}
