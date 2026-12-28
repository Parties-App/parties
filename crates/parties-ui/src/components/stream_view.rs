//! A stream that is watched, in its cell of the canvas
//! ([`super::stream_canvas`]) or on the whole screen: its picture, with who
//! shares it and its format at the top left, the diagnostics card at the top
//! right ([`super::diagnostics`]) and a bar of controls along the bottom.
//!
//! All of that is of this one stream. In a cell every element is named after
//! it (`stream-bar-4-screen`), so no two cells share a name; on the whole
//! screen, where there is one, the names are bare (`stream-bar`).
//!
//! The picture is the live picture of the stream while it has one
//! ([`stream_picture`](super::stream_picture)), else the preview picture the room has of it. A stream
//! that cannot be shown right now says why in one quiet line where its
//! picture would be ([`StreamView::problem`]).
//!
//! A stream is watched as it is sent: the bar has no choice of quality.
//!
//! When the one who shares the screen on show has a camera on as well, the
//! camera is a small picture in a corner of the stream ([`camera`]):
//! it can be dragged, goes to the nearest corner when it is let go, and a
//! button of the bar puts it away and brings it back.
//!
//! Who shares the stream and the bar of controls come and go. In the window
//! (`windowed`) they are there while the pointer is over the picture, or
//! the keyboard in the bar. The diagnostics card, the small picture of the
//! camera and the line that says why there is no picture stay. How large all
//! of it is, and what of it there is on a small picture, is said in one place
//! ([`on_picture`]).
//!
//! On the whole screen ([`StreamFullscreen`]) the stream is all the window
//! draws: no title bar, no lists, no strip. What lies on the
//! picture (who shares it, the bar of controls) fades in when the pointer
//! moves and fades out [`FULLSCREEN_BAR_LINGER`] after it stopped, and the
//! pointer of the mouse is hidden with it; Escape and the button of the
//! bar go back into the window.
//!
//! A double click on the picture leads onto the whole screen, and back.
//!
//! In the middle of the bar, as high as the bar, is the *cursor parking
//! slot*. A pointer that comes to rest in it ([`PARKING_REST`]) is hidden,
//! and so is everything on the picture, without the long wait; it all comes
//! back when the pointer leaves the slot. A pointer on its way from one end
//! of the bar to the other goes through it and parks nowhere. The slot
//! reaches down to the edge of the screen, so a pointer thrown there lands
//! in it.

use lurq::{
    app::events::MouseEvent,
    components::{Column, Row, Spacer, Stack, Text},
    layout::{
        Alignment,
        layout_kind::{Justify, ShrinkLimit},
    },
    node::{CursorIcon, HitTestBehavior},
};

pub(crate) use self::control_bar::bar_button;
pub(super) use self::controls::{BarControl, ControlPlaces};
pub(crate) use self::fullscreen::StreamFullscreen;
pub use self::fullscreen::{FULLSCREEN_BAR_LINGER, PARKING_REST};
pub(super) use self::windowed::{End, Enters, StreamInWindow, StreamInWindowProps};
use self::{
    camera::camera_layer,
    chip::owner_chip,
    control_bar::control_bar,
    fullscreen::{Parking, SLOT_WIDTH, parking_slot},
    holding::Holding,
    on_picture::{LARGE_SIZES, OnPicture},
    windowed::{InWindow, stand_ins},
};
use super::{
    diagnostics::CardShape,
    stream_picture::stream_picture,
    surface::{FILL, surfaced},
};
use crate::{
    commands::Command,
    model::{RoomMember, RoomStream, StreamName, StreamView},
    theme::{
        Animated, Enter, Exit, Surface, TextRole, Tokens, tokens::RADIUS_MENU,
        typography::paragraph,
    },
    view_model::ShellModel,
};

mod camera;
mod chip;
mod control_bar;
mod controls;
mod fullscreen;
mod holding;
mod on_picture;
mod windowed;

/// The widest the line gets that says why a stream has no picture.
const PROBLEM_WIDTH: f32 = 440.0;
/// How far the chip of who shares and the diagnostics card are apart.
const BESIDE_CARD: f32 = 6.0;

/// Where a stream is drawn: what follows the pointer and the keyboard there.
#[derive(Clone, Copy)]
enum Place<'a> {
    /// The cell of this stream.
    Window(&'a InWindow, StreamName),
    Screen(&'a Parking),
}

impl<'a> Place<'a> {
    const fn holding(self) -> &'a Holding {
        match self {
            Self::Window(window, _) => &window.holding,
            Self::Screen(parking) => &parking.holding,
        }
    }

    /// The name of the element `what` here.
    fn id(self, what: &str) -> String {
        match self {
            Self::Window(_, stream) => cell_id(what, stream),
            Self::Screen(_) => what.to_owned(),
        }
    }

    const fn is_screen(self) -> bool {
        matches!(self, Self::Screen(_))
    }
}

/// The name of the element `what` in the cell of a stream.
pub(super) fn cell_id(what: &str, (owner, source): StreamName) -> String {
    format!("{what}-{}-{}", owner.0, source.slug())
}

/// Which of the controls on a picture are stops of Tab.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Stops {
    /// All of them: the stream is alone.
    All,
    /// Those in the bar, after the picture itself. What the others do has a
    /// button there, or is done on the whole screen.
    Bar,
    /// None: the keyboard is on another picture, or was last.
    Nothing,
}

impl Stops {
    fn at_the_bar(self) -> bool {
        self != Self::Nothing
    }

    fn beside_the_bar(self) -> bool {
        self == Self::All
    }
}

/// How a stream is drawn where it is.
#[derive(Clone, Copy)]
struct Drawn<'a> {
    place: Place<'a>,
    /// What there is room for.
    on: OnPicture,
    /// Whether the chip of who shares and the bar of controls are there: they
    /// come and go with the pointer, and fade as they do.
    overlays: bool,
    /// The diagnostics card, where it is open and has the room.
    card: Option<CardShape>,
    stops: Stops,
}

/// The stream itself with everything that lies on it.
///
/// The diagnostics card stays while it is open: it was asked for. On the
/// whole screen the bar has the cursor parking slot in its middle.
fn picture(
    tokens: &Tokens,
    model: &ShellModel,
    stream: &RoomStream,
    owner: Option<&RoomMember>,
    view: &StreamView,
    drawn: Drawn<'_>,
) -> Stack {
    let Drawn {
        place,
        on,
        overlays,
        stops,
        ..
    } = drawn;
    let on_screen = place.is_screen();
    // The whole picture, as on a tile: a shared screen is not cropped.
    let begins = if on_screen { "full" } else { "stream" };
    // While no picture can be made, what the surface holds is the last one
    // from before, and is not shown as if it were live.
    let shown = (view.problem.is_empty())
        .then(|| stream_picture(model, begins, stream))
        .flatten();
    let mut stack = Stack::new().id(place.id("stream-view")).clip();
    stack = if on_screen {
        // There the picture reaches the corners.
        let radius = 0.0;
        surfaced!(
            stack,
            Surface {
                radius,
                ..tokens.well
            }
        )
    } else {
        stack.background(tokens.well.fill).rounded(RADIUS_MENU)
    };
    // On the whole screen the pointer is hidden with the bar. What stays on
    // the picture and has a pointer of its own hides it too.
    let hidden = on_screen && !overlays;
    if hidden {
        stack = stack.cursor(CursorIcon::None);
    }
    if let Some(shown) = shown {
        stack = stack.child(shown);
    } else {
        if !on_screen {
            stack = stack.child(edge(tokens));
        }
        if !view.problem.is_empty() {
            let id = place.id("stream-problem");
            let mut line = problem_line(tokens, &id, &view.problem);
            if let Place::Window(window, _) = place {
                line = line.ref_element(window.line.clone());
            }
            stack = stack.child(problem_on(line, (on, overlays)));
        }
    }
    stack = stack.child(double_click_area(model, view.name(), place));
    let top = along_the_top(tokens, model, (stream, owner, view), drawn);
    let bottom = along_the_bottom(tokens, model, (stream, view), drawn);
    // One layer over the picture holds everything that lies on it, so that
    // no overlay covers another's buttons: the chip and the diagnostics card
    // along the top, the bar along the bottom. Where nothing lies the
    // pointer is on the picture: only what holds something takes it.
    let layer = Column::new()
        .width(FILL)
        .height(FILL)
        .padding(on.sizes().inset)
        .hit_test(HitTestBehavior::ContentOnly)
        .child(top)
        .child(Spacer::new().flex(1.0).pointer_events_none())
        .child(bottom);
    let stack = stack.child(layer);
    let stack = match place {
        Place::Screen(parking) => stack.child(
            Column::new()
                .absolute(0.0, 0.0, FILL, FILL)
                .align_items(Alignment::Center)
                .justify(Justify::End)
                .hit_test(HitTestBehavior::ContentOnly)
                .child(parking_slot(tokens, parking, overlays)),
        ),
        Place::Window(..) => stack,
    };
    // The camera of the one who shares lies over all of it, so that it can
    // be taken hold of wherever it is.
    match view.camera {
        Some(inset) if !inset.hidden => {
            let pointer = if hidden {
                CursorIcon::None
            } else {
                CursorIcon::Move
            };
            stack.child(camera_layer(
                tokens,
                model,
                view.name(),
                (inset, place),
                (on.area, pointer, stops.beside_the_bar()),
            ))
        }
        _ => stack,
    }
}

/// The edge of a stream in the window that has no picture. A picture has none.
/// It lies over the ground and takes no room there, or everything on the
/// picture would move with the first one.
fn edge(tokens: &Tokens) -> Stack {
    Stack::new()
        .key("stream-edge")
        .absolute(0.0, 0.0, FILL, FILL)
        .border_inside(1.0, tokens.block.border)
        .rounded(RADIUS_MENU)
        .pointer_events_none()
}

/// The chip of who shares, and the diagnostics card at the right.
///
/// What comes and goes has a place of its own that stays (a stack as large as
/// what it holds): the one that fades out and the one that fades in lie in it
/// over each other, and nothing beside them moves.
fn along_the_top(
    tokens: &Tokens,
    model: &ShellModel,
    (stream, owner, view): (&RoomStream, Option<&RoomMember>, &StreamView),
    drawn: Drawn<'_>,
) -> Row {
    let Drawn {
        place,
        on,
        overlays,
        stops,
        ..
    } = drawn;
    let mut chip_place = Stack::new()
        .hit_test(HitTestBehavior::ContentOnly)
        .keeps_leaving()
        .flex_shrink(1.0);
    if overlays && on.has_chip() {
        let (chip, name) = (place.id("stream-chip"), place.id("stream-view-owner"));
        chip_place = chip_place.child(
            owner_chip(tokens, stream, owner, (on, &chip, &name))
                .key("stream-owner-chip")
                .entering(tokens.motion, Enter::Fade)
                .leaving(tokens.motion, Exit::Linger),
        );
    }
    let pointer = if place.is_screen() && !overlays {
        CursorIcon::None
    } else {
        CursorIcon::Pointer
    };
    let card = drawn.card.and_then(|shape| {
        super::diagnostics::stream_card(
            tokens,
            model,
            (&place.id("stream-diagnostics"), view.name()),
            &stream.note,
            shape,
            (pointer, stops.beside_the_bar()),
        )
    });
    let space = || Spacer::new().pointer_events_none();
    let (between, beside) = (space().flex(1.0), space().width(BESIDE_CARD));
    let top = Row::new()
        .width(FILL)
        .align_items(Alignment::Start)
        .hit_test(HitTestBehavior::ContentOnly)
        // A window too low for it and the bar has the bar alone.
        .flex_shrink(1.0)
        .shrink_limit(ShrinkLimit::Drop)
        .child(chip_place);
    match (card, place) {
        (None, _) => top.child(between),
        (Some(card), Place::Window(window, _)) => top
            .child(between)
            .child(beside)
            .child(card.ref_element(window.card.clone())),
        (Some(card), Place::Screen(_)) => top.child(between).child(beside).child(card),
    }
}

/// The bar of controls, or what stands in for it while it is away.
fn along_the_bottom(
    tokens: &Tokens,
    model: &ShellModel,
    (stream, view): (&RoomStream, &StreamView),
    drawn: Drawn<'_>,
) -> Row {
    let (motion, place) = (tokens.motion, drawn.place);
    let height = drawn.on.sizes().bar;
    let mut bar_place = Stack::new()
        .hit_test(HitTestBehavior::ContentOnly)
        .flex(1.0)
        .height(height)
        .keeps_leaving();
    if !drawn.on.has_bar() {
        // A double click still leads onto the whole screen, which has it.
    } else if drawn.overlays {
        let bar = control_bar(tokens, model, stream, view, drawn);
        let bar = place.holding().follow(bar);
        bar_place = bar_place.child(
            bar.entering(motion, Enter::Fade)
                .leaving(motion, Exit::Linger),
        );
    } else if let Place::Window(window, _) = place
        && drawn.stops.at_the_bar()
    {
        bar_place = bar_place.child(stand_ins(model, window, (place, drawn.on)));
    }
    Row::new()
        .width(FILL)
        .height(height)
        .hit_test(HitTestBehavior::ContentOnly)
        .child(bar_place)
}

/// What takes a double click on the picture, which leads onto the whole
/// screen and back: over the picture, and under all that lies on it.
///
/// It holds nothing. The toolkit keeps the click on whatever is in an
/// element with a double click back for as long as it may become one: a
/// button in it would answer half a second late.
fn double_click_area(model: &ShellModel, stream: StreamName, place: Place<'_>) -> Stack {
    let moved = model.clone();
    Stack::new()
        .id(place.id("stream-double-click"))
        .absolute(0.0, 0.0, FILL, FILL)
        .on_mouse_move(move |event: MouseEvent| moved.pointer_moved_over(&event, stream))
        .on_dblclick(model.double_click_if_meant(stream, toggle_full_screen(stream, place)))
}

/// Onto the whole screen from the window, and back.
fn toggle_full_screen(stream: StreamName, place: Place<'_>) -> Command {
    Command::SetStreamFullscreen((!place.is_screen()).then_some(stream))
}

/// Why the stream has no picture right now, in the middle of where the
/// picture would be: one quiet line, wrapped where the picture is narrow.
pub(crate) fn problem(tokens: &Tokens, id: &str, said: &str) -> Column {
    in_the_middle(problem_line(tokens, id, said)).padding(LARGE_SIZES.line_inset)
}

/// The same with what may lie on the picture. The line keeps to the room
/// between the chip and the bar while they are there, and where it does not
/// fit it goes. It stays in the middle of the picture, or it would jump as they
/// come: the higher of the two, the bar, decides for both.
fn problem_on(line: Text, (on, overlays): (OnPicture, bool)) -> Column {
    let sizes = on.sizes();
    let beside = if overlays && on.has_bar() {
        sizes.inset + sizes.bar
    } else {
        sizes.line_inset
    };
    let line = line.flex_shrink(1.0).shrink_limit(ShrinkLimit::Drop);
    in_the_middle(line)
        .padding_horizontal(sizes.line_inset)
        .padding_vertical(beside)
}

fn problem_line(tokens: &Tokens, id: &str, said: &str) -> Text {
    paragraph(TextRole::Detail, tokens.text_muted, said)
        .id(id)
        .max_width(PROBLEM_WIDTH)
}

fn in_the_middle(line: Text) -> Column {
    Column::new()
        .width(FILL)
        .height(FILL)
        .align_items(Alignment::Center)
        .justify(Justify::Center)
        .pointer_events_none()
        .child(line)
}
