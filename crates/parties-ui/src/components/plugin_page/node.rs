//! One node of a page as a component of its own, known by its key. It hears
//! when it changes and when what lies in it comes, goes or moves, and of
//! nothing else: so a new page draws what differs and keeps the rest.

use std::sync::{
    Arc, Mutex, OnceLock,
    atomic::{AtomicU64, Ordering},
};

use lurq::{
    app::{
        component::Component,
        ctx::{Ctx, Timeout},
    },
    components::Stack,
    core::{ElementRef, Signal},
    images::ImageData,
    layout::{StackAlignment, layout_kind::SizeBounds, text_style::TextAlign as Drawn},
    node::{BackgroundSize, Element as Built, color::Color},
    ui::TOOLTIP_DELAY,
};
use parties_plugin_api::page::{
    Axis, Element, Label, Length, Node, Picture, Shape, TextAlign, TextRole as Role,
};

use super::{
    bar::Rail,
    board::{PageBoard, locked},
    content::Inked,
    cuts::Cuts,
    faces::Face,
    field_view,
    focus::Heir,
    holders,
    letters::{Letters, SMALLEST},
    look::{Dressed, Look, Paint, ink_of, role},
    on_screen::Standing,
    pictures::{PixelSize, Pixels, wishes::Wish},
    place::{Placed, Sides, Stand, hugs, proportioned, sides},
    progress,
    scene::{Stage, Within, Zoom, scene},
    shown::Seen,
    slider_view::{self, Grip},
    switch_view,
    symbols::symbol,
    thing::{inside, placed},
    used,
    weight::Weight,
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
    theme::{Animated, Tokens, motion::animated::Ring, typography::figures},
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
    pub within: Within,
}

pub(super) struct NodeView {
    /// Tells what this shows, and when it moves, from what others do.
    number: u64,
    /// Where it is drawn, for a picture and a bar.
    place: ElementRef,
    size: Arc<Mutex<Option<(f32, f32)>>>,
    /// Where it lies, if that is directly in a scene, with its turn and its size.
    thing: ElementRef,
    /// See [`super::on_screen`].
    pub stands: Standing,
    /// See [`super::weight`].
    weight: Weight,
    /// Of a slider.
    pub grip: Arc<Grip>,
    /// Of a scroll in a scene.
    rail: Mutex<Option<Arc<Rail>>>,
    /// Of a scene alone.
    stage: OnceLock<Arc<Stage>>,
    /// The pointer or the keyboard is on it.
    pub lit: Signal<bool>,
    /// The pointer is over it.
    under: Signal<bool>,
    /// How often the page had it drawn when it was drawn last, and how pale what it
    /// lies in was then.
    had: Mutex<(u32, f32)>,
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
    /// Where all there is of it is laid out, if that is to be known.
    pub weighed: Option<ElementRef>,
    pub letters: Letters,
    /// For what lies in it.
    pub within: Within,
    /// How large it is drawn.
    pub zoom: Zoom,
    /// Something of it is seen, with all it lies in.
    pub is_seen: bool,
    /// How many pixels of the screen one of the window has.
    pub density: f32,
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
            thing: ElementRef::new(),
            stands: Standing::new(ctx),
            weight: Weight::default(),
            grip: Arc::default(),
            rail: Mutex::new(None),
            stage: OnceLock::new(),
            lit: ctx.signal(false),
            under: ctx.signal(false),
            had: Mutex::new((0, 1.0)),
            rest: OnceLock::new(),
            board: ctx.props::<NodeProps>().board.clone(),
        }
    }

    fn render(&self, ctx: &mut Ctx) -> impl Into<Built> {
        let tokens = tokens(ctx);
        let NodeProps {
            board,
            key,
            stand,
            within,
        } = ctx.props::<NodeProps>().clone();
        let Some(seen) = board.node(&key) else {
            // Its page went before what held it was drawn anew.
            return Built::from(Stack::new().size(0.0, 0.0));
        };
        let node = seen.node();
        let Within::Scene(stage, zoom) = within else {
            let of = self.drawing(ctx, &tokens, (&board, &key, stand), &seen, within);
            return self.drawn(ctx, &of);
        };
        // A thing that came is known as soon as the page that has it is drawn.
        let Some(course) = board.board().flights.of(&key) else {
            return Built::from(Stack::new().size(0.0, 0.0));
        };
        let now = board.board().turns.now();
        let inside = inside((&stage, zoom), (&key, node, &self.thing), (&course, now));
        let within = Within::Thing(inside.clone());
        let of = self.drawing(ctx, &tokens, (&board, &key, stand), &seen, within);
        let is_gone = course.is_gone(zoom, now);
        placed(self.drawn(ctx, &of), &course, &inside, is_gone)
    }

    fn on_unmounted(&self) {
        self.board.wishes_none(self.number);
    }
}

impl Drawing<'_> {
    /// How many pixels of the screen something of this length covers.
    pub fn pixels(&self, length: f32) -> f32 {
        length * self.zoom.most * self.density
    }

    /// The ring of what the keyboard is on, as wide on the screen as everywhere. What is
    /// on its way to another size has none until it is there: one would be made for the
    /// size it goes to.
    pub fn ringed<T: Animated>(&self, place: T, ring: Color, at: Ring) -> T {
        let scale = self.zoom.least.max(SMALLEST);
        match &self.within {
            Within::Thing(inside) if inside.is_growing => place.ringed_no_more(),
            _ => place.ringed_in_scale(ring, at, scale),
        }
    }

    /// The least side of what is pressed: it is so large on the screen, however
    /// small its scene is drawn.
    pub fn least(&self) -> f32 {
        self.zoom.laid_out(used::least(self.board.touch()))
    }
}

/// What the window knows a node by. The keys are words of the plugin, and must not
/// be taken for something of the client's.
pub(super) fn id_of(key: &str) -> String {
    format!("page:{key}")
}

impl NodeView {
    fn drawing<'a>(
        &self,
        ctx: &Ctx,
        tokens: &'a Tokens,
        (board, key, stand): (&'a PageBoard, &'a Arc<str>, Stand),
        seen: &'a Seen,
        within: Within,
    ) -> Drawing<'a> {
        let node = seen.node();
        let (zoom, pale, is_shown) = match &within {
            Within::Thing(inside) => (inside.zoom, inside.pale, inside.is_seen),
            Within::Page(_) | Within::Scene(..) => (Zoom::NONE, 1.0, true),
        };
        let paint = Paint::of(tokens, seen.opacity() * pale);
        let look = Look::of(&paint, &node.style);
        let letters = Letters::of(zoom);
        let inked = Inked {
            app: ctx.app_ref(),
            seen,
            letters,
            pressed: zoom.laid_out(used::least(board.touch())),
        };
        let weighed = (self.weight).of((board, inked), &look, &within, &self.place);
        let (within, weighed) = match within {
            Within::Page(cuts) if Cuts::has(node) => {
                let cuts = cuts.and(self.number, &self.place, node);
                (Within::Page(cuts), Some(self.place.clone()))
            }
            within => (within, weighed),
        };
        Drawing {
            board,
            key,
            seen,
            node,
            sides: sides(node, stand),
            hugs: hugs(node, stand),
            weighed,
            look,
            letters,
            within,
            zoom,
            is_seen: is_shown && paint.seen > 0.0,
            density: ctx.window().info().scale_factor,
            is_by_person: {
                let now = (seen.wakes, pale);
                std::mem::replace(&mut *locked(&self.had), now) == now
            },
            paint,
        }
    }

    fn drawn(&self, ctx: &mut Ctx, of: &Drawing<'_>) -> Built {
        let (board, key, node) = (of.board, of.key, of.node);
        if matches!(node.element, Element::Progress(_)) || node.element.picture().is_some() {
            self.watch(of);
        }
        if node.element.picture().is_none() {
            board.wishes_none(self.number);
        }
        if !matches!(node.element, Element::Clock(_) | Element::Progress(_)) {
            board.board().beats.stays(key);
        }
        match &node.element {
            Element::Row => holders::row(of),
            Element::Column => holders::column(of),
            Element::Stack => holders::stack(of),
            Element::Scroll(scroll) => holders::scroll(self, of, *scroll),
            Element::Text(label) => words(of, label),
            Element::Image(picture) => self.image(of, picture),
            Element::Icon(name) => sign(of, name),
            Element::Avatar(member) => face(of, *member),
            Element::Button(button) => {
                self.takes_focus(ctx, of, &self.place);
                if button.bare {
                    self.rests(ctx);
                }
                used::button(self, of, button)
            }
            Element::Link(link) => {
                self.takes_focus(ctx, of, &self.place);
                used::link(self, of, link)
            }
            Element::TextField(field) => match board.field(key) {
                Some(parts) => {
                    self.takes_focus(ctx, of, &parts.edits.element_ref());
                    field_view::field(self, ctx, of, field, &parts)
                }
                None => absent(of),
            },
            Element::Slider(slider) => match board.along(key) {
                Some(along) => {
                    self.takes_focus(ctx, of, &self.place);
                    slider_view::slider(self, ctx, of, slider, along)
                }
                None => absent(of),
            },
            Element::Toggle(toggle) => match board.is_on(key) {
                Some(is_on) => {
                    self.takes_focus(ctx, of, &self.place);
                    switch_view::switch(self, of, toggle, &is_on)
                }
                None => absent(of),
            },
            Element::Progress(progress) => match progress.shape {
                Shape::Bar => progress::bar(self, of, progress),
                Shape::Ring => progress::ring(self, of, progress),
            },
            Element::Clock(clock) => progress::clock(of, clock),
            Element::Divider => divider(of),
            Element::Scene(size) => {
                let stage = self.stage.get_or_init(|| Stage::new(*size));
                scene(of, *size, stage)
            }
        }
    }
}

/// A control whose page went before the board knew what is in it: its place is there,
/// with the look the page gave it, and nothing in it.
fn absent(of: &Drawing<'_>) -> Built {
    Stack::new()
        .class("absent")
        .sized(of.sides)
        .dressed(of)
        .into()
}

fn words(of: &Drawing<'_>, label: &Label) -> Built {
    let ink = ink_of(&of.paint, &of.node.style, label.role);
    let (letters, all) = (role(label.role), of.seen.text());
    let drawn = match label.lines {
        0 => of.letters.lines(letters, ink, all),
        1 => of.letters.line(letters, ink, &first_lines(all, 1)),
        lines => {
            let first = first_lines(all, lines.into());
            of.letters
                .lines(letters, ink, &first)
                .max_lines(lines.into())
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
        .dressed(of)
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
pub(super) fn square(node: &Node, own: f32) -> f32 {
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
        .dressed(of)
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
        .dressed(of)
        .into()
}

impl NodeView {
    /// Hears how large its place is, which a picture is made for and what goes by the
    /// time moves by. It is drawn again when that is another pixel of the screen.
    fn watch(&self, of: &Drawing<'_>) {
        let size = Arc::clone(&self.size);
        let (board, key) = (Arc::downgrade(of.board.board()), Arc::clone(of.key));
        let scale = of.pixels(1.0);
        self.place.observe_rect(move |rect| {
            let now = (rect.width, rect.height);
            let had = locked(&size).replace(now);
            let is_other = had.map(|had| pixels_of(had, scale)) != Some(pixels_of(now, scale));
            if let Some(board) = board.upgrade().filter(|_| is_other) {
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

    /// What is scrolled along this axis.
    pub fn rail(&self, axis: Axis) -> Arc<Rail> {
        let mut rail = locked(&self.rail);
        let had = rail.take().filter(|rail| rail.is_along(axis));
        let now = had.unwrap_or_else(|| Rail::new(axis, self.place()));
        Arc::clone(rail.insert(now))
    }

    pub fn place(&self) -> ElementRef {
        self.place.clone()
    }

    /// How large it is where it is laid out. `None` while it is not.
    pub fn laid_out(&self) -> Option<(f32, f32)> {
        *locked(&self.size)
    }

    /// The same in pixels of the screen.
    pub fn pixel_size(&self, of: &Drawing<'_>) -> Option<PixelSize> {
        self.laid_out().map(|size| pixels_of(size, of.pixels(1.0)))
    }

    /// The pixels of `picture` for the place this has.
    pub fn pixels(&self, of: &Drawing<'_>, picture: &Picture) -> Pixels {
        let size = self.pixel_size(of);
        if let Some(size) = size.filter(|(width, height)| *width > 0 && *height > 0) {
            let picture = picture.clone();
            of.board.wishes(self.number, Wish { picture, size });
        }
        of.board.pixels(picture, size)
    }

    fn image(&self, of: &Drawing<'_>, picture: &Picture) -> Built {
        let own = of.board.size_of(picture).unwrap_or_default();
        let sides = proportioned(of.sides, (own.0 as f32, own.1 as f32));
        let place = Stack::new().sized(sides).dressed(of);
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
}

fn pixels_of((width, height): (f32, f32), scale: f32) -> PixelSize {
    let pixels = |side: f32| (side * scale).ceil().max(0.0) as u32;
    (pixels(width), pixels(height))
}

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
