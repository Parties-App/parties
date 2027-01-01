//! One node of a page as a component of its own, known by its key. It hears
//! when it changes and when what lies in it comes, goes or moves, and of
//! nothing else: so a new page draws what differs and keeps the rest.

use std::sync::{
    Arc, Mutex, OnceLock,
    atomic::{AtomicU32, AtomicU64, Ordering},
};

use lurq::{
    app::{
        component::Component,
        ctx::{Ctx, Timeout},
    },
    components::{Rect, Stack},
    core::{ElementRef, Signal},
    images::ImageData,
    layout::{StackAlignment, layout_kind::SizeBounds, text_style::TextAlign as Drawn},
    node::{BackgroundSize, Element as Built},
    ui::TOOLTIP_DELAY,
};
use parties_plugin_api::page::{
    Clock, Element, Label, Length, Node, Picture, Progress, Shape, TextAlign, TextRole as Role,
};

use super::{
    board::{PageBoard, Seen, locked},
    faces::Face,
    field_view,
    focus::Heir,
    holders,
    look::{Dressed, Look, Paint, ink_of, role},
    moving::{moves, seconds_of, share_of, written},
    pictures::{PixelSize, Pixels, wishes::Wish},
    place::{Placed, Side, Sides, Stand, hugs, sides},
    slider_view, switch_view,
    symbols::symbol,
    used,
    words::first_lines,
};
use crate::{
    components::{
        avatar::{AvatarLook, avatar_with},
        control::{Role as Is, Said},
        icon::icon,
        surface::FILL,
        tokens,
    },
    model::Avatar,
    theme::typography::{figures, paragraph_at_once, text_at_once},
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
    /// The pointer or the keyboard is on it.
    pub lit: Signal<bool>,
    /// The pointer is over it.
    under: Signal<bool>,
    /// How often the page had it drawn when it was drawn last.
    wakes: AtomicU32,
    /// The pointer has to rest on it for that. Only what has a hint has one.
    rest: OnceLock<Timeout>,
    board: PageBoard,
}

/// What a node is drawn from.
pub(super) struct Drawing<'a> {
    pub paint: Paint<'a>,
    pub board: &'a PageBoard,
    pub key: &'a Arc<str>,
    pub seen: &'a Seen,
    pub node: &'a Node,
    pub sides: Sides,
    /// By the axes: it is only as long as what is in it.
    pub hugs: [bool; 2],
    pub look: Look,
    /// It is drawn anew for what the person did, and not for the page. Only then
    /// something blends: what a page changes is there at once. A page can change
    /// all it has with every turn, and the frames of a blend are not in the turn
    /// they come after. The focus ring of the one control that has it is the
    /// control's own, and blends for both.
    pub is_by_person: bool,
}

impl Component for NodeView {
    type Props = NodeProps;

    fn create(ctx: &mut Ctx) -> Self {
        static NUMBERS: AtomicU64 = AtomicU64::new(0);
        Self {
            number: NUMBERS.fetch_add(1, Ordering::Relaxed),
            place: ElementRef::new(),
            size: Arc::default(),
            lit: ctx.signal(false),
            under: ctx.signal(false),
            wakes: AtomicU32::new(0),
            rest: OnceLock::new(),
            board: ctx.props::<NodeProps>().board.clone(),
        }
    }

    fn render(&self, ctx: &mut Ctx) -> impl Into<Built> {
        let tokens = tokens(ctx);
        let NodeProps { board, key, stand } = ctx.props::<NodeProps>().clone();
        let Some(seen) = board.node(&key) else {
            // Its page went before what held it was drawn anew.
            return Built::from(Stack::new().size(0.0, 0.0));
        };
        let node = seen.node();
        let paint = Paint::of(&tokens, seen.opacity());
        let of = Drawing {
            board: &board,
            key: &key,
            seen: &seen,
            node,
            sides: sides(node, stand),
            hugs: hugs(node, stand),
            look: Look::of(&paint, &node.style),
            is_by_person: self.wakes.swap(seen.wakes, Ordering::Relaxed) == seen.wakes,
            paint,
        };
        let is_bar =
            matches!(&node.element, Element::Progress(progress) if progress.shape == Shape::Bar);
        if is_bar || node.element.picture().is_some() {
            self.watch(ctx, &of);
        }
        if node.element.picture().is_none() {
            board.wishes_none(self.number);
        }
        if !is_bar && !matches!(node.element, Element::Clock(_)) {
            board.board().beats.stays(&key);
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
                self.takes_focus(ctx, &of, &self.place);
                if button.bare {
                    self.rests(ctx);
                }
                used::button(self, &of, button)
            }
            Element::Link(link) => {
                self.takes_focus(ctx, &of, &self.place);
                used::link(self, &of, link)
            }
            Element::TextField(field) => match board.field(&key) {
                Some(parts) => {
                    self.takes_focus(ctx, &of, &parts.edits.element_ref());
                    field_view::field(self, ctx, &of, field, &parts)
                }
                None => absent(&of),
            },
            Element::Slider(slider) => match board.along(&key) {
                Some(along) => {
                    self.takes_focus(ctx, &of, &self.place);
                    slider_view::slider(self, &of, slider, along)
                }
                None => absent(&of),
            },
            Element::Toggle(toggle) => match board.is_on(&key) {
                Some(is_on) => {
                    self.takes_focus(ctx, &of, &self.place);
                    switch_view::switch(self, &of, toggle, &is_on)
                }
                None => absent(&of),
            },
            Element::Progress(progress) if is_bar => self.bar(&of, progress),
            Element::Clock(clock) => self.clock(&of, clock),
            Element::Divider => divider(&of),
            Element::Scene(_) | Element::Progress(_) => absent(&of),
        }
    }

    fn on_unmounted(&self) {
        self.board.wishes_none(self.number);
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
    let ink = ink_of(&of.paint, &of.node.style, label.role);
    let (letters, all) = (role(label.role), of.seen.text());
    let drawn = match label.lines {
        0 => paragraph_at_once(letters, ink, all),
        1 => text_at_once(letters, ink, &first_lines(all, 1)),
        lines => {
            paragraph_at_once(letters, ink, &first_lines(all, lines.into())).max_lines(lines.into())
        }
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
    let ink = of.paint.ink(&of.node.style, of.paint.text);
    let drawn = symbol(name).map(|one| icon(one, square(of.node, ICON), ink));
    let place = in_the_middle(of).with_children(drawn);
    named(place, of).into()
}

fn face(of: &Drawing<'_>, member: u64) -> Built {
    let person = of.seen.shown.people.get(&member);
    let nobody = Avatar::monogram("");
    let shown = person.map_or(&nobody, |person| &person.avatar);
    let size = face_size(of.node);
    let look = AvatarLook::plain(size)
        .speaking(of.seen.shown.speaking.contains(&member))
        .on_page();
    let picture = match of.board.board().face(of.key) {
        Face::Later => Some(Stack::new().size(size, size)),
        Face::Here(pixels) => {
            // Cut by what it lies in, as every other picture of a member is: by
            // itself it is as round, but not at each pixel of the edge.
            let pixels = covering(of, pixels, 0.0).size(size, size);
            let round = Stack::new().size(size, size).rounded(size / 2.0).clip();
            Some(round.child(pixels))
        }
        Face::Letters => None,
    };
    let drawn = avatar_with(&of.paint, picture, &shown.initials, look);
    let place = in_the_middle(of).child(drawn);
    let is_quiet = of.node.name.is_some();
    match person.filter(|_| !is_quiet) {
        Some(person) => place.role(Is::Image).called(&person.name).into(),
        None => named(place, of).into(),
    }
}

/// How wide and high the picture of a member is in its node.
pub(super) fn face_size(node: &Node) -> f32 {
    square(node, AVATAR)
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
    let ink = of.paint.ink(&of.node.style, of.paint.divider);
    Stack::new()
        .background(ink)
        .sized(of.sides)
        .dressed(&of.look)
        .into()
}

impl NodeView {
    /// Hears how large its place is in pixels of the screen, which a picture
    /// is made for and a bar moves by.
    fn watch(&self, ctx: &Ctx, of: &Drawing<'_>) {
        let scale = ctx.window().info().scale_factor;
        let size = Arc::clone(&self.size);
        let (board, key) = (Arc::downgrade(of.board.board()), Arc::clone(of.key));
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
            let board = board.upgrade().filter(|_| hear(rect.width, rect.height));
            if let Some(board) = board {
                board.draws_again(&key);
            }
        });
    }

    /// The timer for as long as the pointer has to rest on it. The toolkit makes
    /// one only while it draws.
    fn rests(&self, ctx: &mut Ctx) {
        self.rest.get_or_init(|| {
            let lit = self.lit.clone();
            ctx.create_timeout(TOOLTIP_DELAY, move || lit.set(true))
        });
    }

    /// Hears whether the pointer is over it. Who asks is drawn anew when it
    /// comes and when it goes.
    pub fn under(&self) -> Signal<bool> {
        self.under.get();
        self.under.clone()
    }

    pub fn rest(&self) -> Option<Timeout> {
        self.rest.get().cloned()
    }

    /// Takes the focus of what is gone, if it is to have that.
    fn takes_focus(&self, ctx: &Ctx, of: &Drawing<'_>, place: &ElementRef) {
        let me = Heir::Node(Arc::clone(of.key));
        if of.board.board().focus.goes_to(&me) {
            ctx.focus(place);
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
            let picture = picture.clone();
            of.board.wishes(self.number, Wish { picture, size });
        }
        of.board.pixels(picture, size)
    }

    fn image(&self, of: &Drawing<'_>, picture: &Picture) -> Built {
        let own = of.board.size_of(picture).unwrap_or_default();
        let sides = proportioned(of.sides, own);
        let place = Stack::new().sized(sides).dressed(&of.look);
        let place = named(place.ref_element(self.place()), of);
        let place = match self.pixels(of, picture) {
            Pixels::Nothing => place,
            Pixels::Later => place.background(of.paint.block.fill),
            Pixels::Here(pixels) => {
                let picture = covering(of, pixels, of.node.style.radius);
                // It is as large as its place, once that has a size.
                let whole = picture.width(FILL).height(FILL);
                place.child(whole.drop_outside(SizeBounds::new()))
            }
        };
        place.into()
    }

    fn bar(&self, of: &Drawing<'_>, progress: &Progress) -> Built {
        let length = self.known_size().map_or(0, |(width, _)| width) as f32;
        let time = of.board.now_ms();
        let now = share_of(&progress.value, time, length);
        let beats = &of.board.board().beats;
        if moves(&progress.value) {
            beats.moves(of.key, time, now.and_then(|now| now.until_ms));
        } else {
            beats.stays(of.key);
        }
        let share = now.map_or(0.0, |now| now.is);
        let ink = of.paint.ink(&of.node.style, of.paint.accent);
        let mut track = Stack::new()
            .ref_element(self.place())
            .background(of.paint.switch_track)
            .rounded(ROUND)
            .clip()
            .sized(of.sides)
            .dressed(&of.look);
        // An empty name says that nothing is read of it.
        let called = match of.node.name {
            Some(_) => of.seen.name(),
            None => Some(of.seen.text()),
        };
        if let Some(called) = called {
            track = track.role(Is::Status).called(called);
        }
        let full = lurq::node::dimension::Dimension::Pct(share * 100.0);
        let full = Rect::new(full, FILL).background(ink).rounded(ROUND);
        // How far it is says nothing of how much room the bar takes.
        track.child(full.drop_outside(SizeBounds::new())).into()
    }

    fn clock(&self, of: &Drawing<'_>, clock: &Clock) -> Built {
        let party_ms = of.board.now_ms();
        let now = party_ms.map(|now| seconds_of(clock, now));
        let until = now.and_then(|now| now.until_ms);
        of.board.board().beats.moves(of.key, party_ms, until);
        // Nothing is shown of a time that is not known.
        let time = now.map(|now| written(now.is)).unwrap_or_default();
        let ink = ink_of(&of.paint, &of.node.style, clock.role);
        figures(text_at_once(role(clock.role), ink, &time))
            .padding_custom(holders::padding(&of.node.style))
            .sized(of.sides)
            .dressed(&of.look)
            .into()
    }
}

/// Rounds the ends of anything that is as low as a bar.
const ROUND: f32 = 999.0;

/// What covers a place with a picture. It is a thing of its own: the toolkit
/// fades one that is nothing else without a layer, and the line around its place
/// lies over it.
pub(super) fn covering(of: &Drawing<'_>, pixels: ImageData, radius: f32) -> Stack {
    Stack::new()
        .rounded(radius)
        .pointer_events_none()
        .background_image(pixels)
        .background_size(BackgroundSize::Cover)
        .opacity(of.paint.seen)
}

/// The sides of a picture whose file has the size `own`: a side the page
/// leaves open is as long as it is there, or follows from the other one.
fn proportioned(sides: Sides, own: PixelSize) -> Sides {
    let (width, height) = (own.0 as f32, own.1 as f32);
    let by = |other: f32, side: f32, of: f32| if of > 0.0 { other * side / of } else { 0.0 };
    let (wide, high) = match (sides.width, sides.height) {
        (Side::Own, Side::Pixels(said)) => (by(said, width, height), said),
        (Side::Pixels(said), Side::Own) => (said, by(said, height, width)),
        // The other is as long as what holds the picture makes it.
        _ => (width, height),
    };
    sides.otherwise_wide(wide).otherwise_high(high)
}
