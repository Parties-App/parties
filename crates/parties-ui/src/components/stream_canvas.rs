//! The canvas: the middle of the window while streams are watched, with a
//! cell for each of them, and the strip of the room's streams and people
//! under it ([`super::stream_strip`]).
//!
//! How the cells lie is the rule of [`arrange`]: it runs when a stream comes
//! or goes, when the shape of a picture is known or changes, and when the
//! canvas changes its size. Every cell is keyed by its stream, so a picture
//! that stays is the same one wherever it moves. With one stream its cell is
//! the whole canvas.
//!
//! While a stream has the whole screen the window is as large as the
//! monitor, which is no size of the canvas: it stays laid out as it was in
//! the window, and is that again when the window is back ([`InWindow`]).
//!
//! A minimised window may be told that it has no size at all. Then nothing is
//! laid out: what was is there again with the window.
//!
//! A stream that comes beside others grows into its cell, and one that goes
//! fades where it was, under the others, which are in their new places at once
//! ([`leaving::Below`]).
//!
//! A stream that was moved to a window of its own
//! ([`PopOut`](super::pop_out::PopOut)) has no cell. When none but such are
//! watched, the canvas says where they are and brings them back.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

use lurq::{
    app::{
        component::Component,
        ctx::{Ctx, FocusHandle},
    },
    components::{Column, Spacer, Stack},
    core::ElementRef,
    layout::{Alignment, layout_kind::Justify},
    node::Element,
};

use super::{
    activity_page::page_and_strip,
    control::{Role, Said},
    icon::{Icon, icon},
    party_settings::primary_button,
    stream_strip::{GAP, STRIP, StreamStrip, StreamStripProps},
    stream_view::{StreamInWindow, StreamInWindowProps, cell_id},
    surface::{FILL, surfaced},
    tokens,
};
use crate::{
    commands::Command,
    model::{
        Arrangement, CanvasLayout, Cell, STRIP_TILES_FROM, StreamName, UNKNOWN_RATIO, UserId,
        VoiceRoom, arrange, picture_ratio,
    },
    msg,
    theme::{
        Animated, Enter, Exit, Surface, TextRole, Tokens, tokens::RADIUS_MENU, typography::text,
    },
    view_model::{ShellModel, set_if_changed},
};

mod leaving;
mod pictures;
mod stops;

use leaving::Below;
use pictures::{Picture, Pictures};
use stops::{Stop, stops};

/// The room the words of a canvas without a picture keep to its edges.
const WORDS_INSET: f32 = 24.0;

/// How long a window that leaves the whole screen may take to its own size,
/// from the first other size it has: a system may shrink it in steps.
const COMES_BACK: Duration = Duration::from_secs(2);

/// What has taken the place of the tiles of `room`: the page of an activity, or
/// the streams that are watched, in a stage of `size`.
pub(super) fn in_place_of_tiles(
    model: &ShellModel,
    room: &VoiceRoom,
    (me, size): (UserId, (f32, f32)),
) -> Option<Element> {
    let page = model.activity_page();
    let page = page.filter(|page| page.fills(model.switcher().view, room.id));
    if let Some(page) = page {
        return Some(page_and_strip(model, room, page, (me, size)).into());
    }
    let watched = [model.canvas(), model.popped_out()].concat();
    let is_watched = watched.into_iter().any(|name| room.stream(name).is_some());
    is_watched.then(|| canvas_and_strip(model, room, (me, size)).into())
}

/// The middle panel while streams of `room` are watched: the canvas and the
/// strip, in a stage of `size`.
fn canvas_and_strip(
    model: &ShellModel,
    room: &VoiceRoom,
    (me, size): (UserId, (f32, f32)),
) -> Column {
    let canvas = StreamCanvasProps {
        model: model.clone(),
        room: room.clone(),
        size: (size.0, (size.1 - STRIP - GAP).max(0.0)),
    };
    let strip = StreamStripProps {
        model: model.clone(),
        me,
        room: room.clone(),
        on_canvas: model.canvas(),
        apart: model.popped_out(),
        tiles_from: STRIP_TILES_FROM,
        width: size.0,
    };
    // Named, both: a component without a key is another one whenever
    // something before it has a component more or less.
    let canvas = Element::component_keyed::<StreamCanvas>("stream-canvas", canvas);
    let strip = Element::component_keyed::<StreamStrip>("stream-strip", strip);
    Column::new()
        .width(FILL)
        .flex(1.0)
        .spacing(GAP)
        .child(canvas)
        .child(strip)
}

#[derive(Clone, PartialEq)]
struct StreamCanvasProps {
    model: ShellModel,
    room: VoiceRoom,
    size: (f32, f32),
}

struct StreamCanvas {
    model: ShellModel,
    laid_out: Mutex<LaidOut>,
    pictures: Arc<Pictures>,
    focus: FocusHandle,
    below: Below,
}

/// The layout that is drawn, and what it was made of.
#[derive(Default)]
struct LaidOut {
    streams: Vec<StreamName>,
    ratios: Vec<f32>,
    /// `None` until the canvas was laid out once.
    size: Option<(f32, f32)>,
    layout: CanvasLayout,
    /// The shape of the pictures the streams last had. A stream whose
    /// picture went, while another has the whole screen, keeps its shape.
    known: HashMap<StreamName, f32>,
    /// Set while a stream has the whole screen, and until the window is back
    /// at a size of its own.
    in_window: Option<InWindow>,
}

/// How the canvas lies in the window while the window is as large as the
/// monitor. What is laid out for the monitor never decides how it lies in the
/// window: it would stay there, being less than a tenth worse.
struct InWindow {
    /// `None` when the canvas came while a stream had the whole screen.
    size: Option<(f32, f32)>,
    /// `None` when nothing is to stay: the streams are others now.
    arrangement: Option<Arrangement>,
    /// The size a canvas would have on the whole screen. The state leaves it
    /// before the window does, and long before a minimised one.
    on_screen: (f32, f32),
    /// When the window first had another size than that again.
    left: Option<Instant>,
}

impl InWindow {
    /// The size to lay the canvas out at, when the window has room for
    /// `size` at `now`.
    fn size_for(&mut self, size: (f32, f32), full_screen: bool, now: Instant) -> (f32, f32) {
        if full_screen {
            self.on_screen = size;
            self.left = None;
            return self.size.unwrap_or(size);
        }
        if size != self.on_screen {
            self.left.get_or_insert(now);
        }
        size
    }

    /// Whether the window has had a size of its own for long enough.
    fn is_over(&self, now: Instant) -> bool {
        self.left
            .is_some_and(|left| now.saturating_duration_since(left) > COMES_BACK)
    }
}

impl LaidOut {
    /// Lays `streams` out in a canvas of `size` at `now`. A canvas of no size
    /// changes nothing.
    fn follow(
        &mut self,
        model: &ShellModel,
        streams: &[StreamName],
        size: (f32, f32),
        now: Instant,
    ) {
        if size.0 <= 0.0 || size.1 <= 0.0 {
            return;
        }
        let ratios = self.ratios_of(model, streams);
        let same_streams = self.streams == streams;
        let full_screen = model.full_screen().is_some();
        let (size, previous) = self.place(size, same_streams, full_screen, now);
        if same_streams && self.ratios == ratios && self.size == Some(size) {
            return;
        }
        let layout = arrange(&ratios, size, previous.as_ref());
        if let Some(in_window) = &mut self.in_window
            && full_screen
            && in_window.size.is_some()
        {
            in_window.arrangement.clone_from(&layout.arrangement);
        }
        self.layout = layout;
        self.streams = streams.to_vec();
        self.ratios = ratios;
        self.size = Some(size);
    }

    /// Where `stream` lies, unless it came while nothing was laid out.
    fn cell_of(&self, stream: StreamName) -> Option<&Cell> {
        let place = self.streams.iter().position(|laid| *laid == stream)?;
        self.layout.cells.get(place)
    }

    /// The shapes of the pictures of `streams`.
    fn ratios_of(&mut self, model: &ShellModel, streams: &[StreamName]) -> Vec<f32> {
        self.known.retain(|stream, _| streams.contains(stream));
        for stream in streams {
            if let Some(picture) = model.stream_surface(stream.0, stream.1) {
                let ratio = picture_ratio(picture.width(), picture.height());
                self.known.insert(*stream, ratio);
            }
        }
        let ratio = |stream| self.known.get(stream).copied().unwrap_or(UNKNOWN_RATIO);
        streams.iter().map(ratio).collect()
    }

    /// The size to lay the canvas out at, when the window has room for
    /// `size`, and the arrangement that stays there unless another is much
    /// better. Only another set of streams may turn the canvas over for a
    /// small gain.
    fn place(
        &mut self,
        size: (f32, f32),
        same_streams: bool,
        full_screen: bool,
        now: Instant,
    ) -> ((f32, f32), Option<Arrangement>) {
        // Before the next one begins: nothing may have been laid out since.
        self.in_window.take_if(|in_window| in_window.is_over(now));
        let shown = &self.layout.arrangement;
        if full_screen {
            self.in_window.get_or_insert_with(|| InWindow {
                size: self.size,
                arrangement: shown.clone(),
                on_screen: size,
                left: None,
            });
        }
        let Some(in_window) = &mut self.in_window else {
            return (size, shown.clone().filter(|_| same_streams));
        };
        if !same_streams {
            in_window.arrangement = None;
        }
        let size = in_window.size_for(size, full_screen, now);
        let previous = in_window.arrangement.clone();
        if !full_screen && in_window.size == Some(size) {
            self.in_window = None;
        }
        (size, previous)
    }
}

impl Component for StreamCanvas {
    type Props = StreamCanvasProps;

    fn create(ctx: &mut Ctx) -> Self {
        let model = ctx.props::<StreamCanvasProps>().model.clone();
        model.forget_the_passed_keyboard();
        let pictures = Arc::new(Pictures::new());
        let under = Arc::clone(&pictures);
        ctx.watch(&model.watching_signal(), move |watching| {
            if watching.full_screen.is_some() {
                under.screen_is_taken();
            }
        });
        Self {
            model,
            laid_out: Mutex::default(),
            pictures,
            focus: ctx.focus_handle(),
            below: Below::default(),
        }
    }

    fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
        let tokens = tokens(ctx);
        let StreamCanvasProps { model, room, size } = ctx.props::<StreamCanvasProps>().clone();
        let mut streams = model.canvas();
        streams.retain(|name| room.stream(*name).is_some());
        let now = Instant::now();
        if let Some(place) = self.pictures.draws(&model, &streams) {
            ctx.focus_visible(&place);
        }
        let mut laid_out = self.laid_out();
        laid_out.follow(&model, &streams, size, now);
        // By name: a window of no size has the cells of before, whatever is
        // watched by now.
        let cells = streams
            .iter()
            .filter_map(|name| Some((name, laid_out.cell_of(*name)?)));
        let alone = laid_out.streams.len() == 1;
        let has_camera_room = |cell: &Cell| alone || cell.holds_camera();
        // The owner of the state asks for the cameras these have room for.
        let camera_cells = cells.clone();
        let camera_cells = camera_cells.filter(|(_, cell)| has_camera_room(cell));
        let camera_cells = camera_cells.map(|(stream, _)| *stream).collect();
        set_if_changed(&model.camera_cells_signal(), camera_cells);

        // Tab comes to one of them: where the keyboard was, or the first.
        let kept = self.pictures.kept.get();
        let kept = kept.filter(|name| streams.contains(name));
        let kept = kept.or(streams.first().copied());
        let cells: Vec<_> = cells
            .filter_map(|(name, cell)| Some((*name, *cell, self.pictures.of(*name)?)))
            .collect();
        let mut canvas = Stack::new()
            .id("stream-canvas")
            .width(FILL)
            .flex(1.0)
            .role(Role::Group)
            .called(msg::control_canvas())
            .keeps_leaving();
        if !alone && !cells.is_empty() {
            let all = cells.iter().map(|(stream, cell, picture)| Stop {
                stream: *stream,
                cell: *cell,
                place: picture.stop.clone(),
            });
            let all: Vec<_> = all.collect();
            let who = (&room, model.me().user);
            canvas = canvas.child(stops(
                (&model, who),
                &all,
                (&self.pictures.kept, kept),
                &ctx.focus_handle(),
            ));
        }
        if !tokens.motion.is_reduced() {
            for place in self.below.places(&streams, now) {
                canvas = canvas.child(place);
            }
        }
        for (name, cell, picture) in cells {
            let place = cell_place(&tokens, name, (cell, alone), &picture);
            let props = StreamInWindowProps {
                model: model.clone(),
                name,
                room: room.clone(),
                cell,
                fills_canvas: alone,
                has_camera_room: has_camera_room(&cell),
                place: picture.place,
                stop: picture.stop,
                enters: picture.enters,
                controls: picture.controls,
                kept: self.pictures.kept.clone(),
                has_stops: kept == Some(name),
            };
            let key = cell_id("stream-in-window", name);
            canvas =
                canvas.child(place.child(Element::component_keyed::<StreamInWindow>(key, props)));
        }
        if streams.is_empty() {
            canvas = canvas.child(in_own_window(&tokens, &model, &self.pictures.bring_back));
        }
        canvas
    }

    fn after_layout(&self) {
        if let Some(place) = self.pictures.laid_out(&self.model) {
            self.focus.focus_visible(&place);
        }
    }
}

impl StreamCanvas {
    fn laid_out(&self) -> MutexGuard<'_, LaidOut> {
        self.laid_out.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The place of a cell, which comes and goes with its stream. `alone` it is
/// the whole canvas, however large that is laid out.
fn cell_place(
    tokens: &Tokens,
    stream: StreamName,
    (cell, alone): (Cell, bool),
    picture: &Picture,
) -> Stack {
    let place = Stack::new().key(cell_id("stream-cell", stream));
    let place = if alone {
        place.absolute(0.0, 0.0, FILL, FILL)
    } else {
        place.absolute(cell.x, cell.y, cell.width, cell.height)
    };
    let motion = tokens.motion;
    // With less motion a picture is there at once, and gone at once.
    let place = if motion.is_reduced() {
        place
    } else {
        place.leaving(motion, Exit::Fade)
    };
    if picture.came {
        place.entering(motion, Enter::Tile)
    } else {
        place
    }
}

/// What stands on the canvas while the streams that are watched are in
/// windows of their own: that they are, and the way back.
fn in_own_window(tokens: &Tokens, model: &ShellModel, button: &ElementRef) -> Column {
    let apart = model.popped_out().len();
    let (line, hint, bring_back) = if apart > 1 {
        (
            msg::stream_own_windows(apart),
            msg::stream_own_windows_hint(),
            msg::stream_bring_all_back(),
        )
    } else {
        (
            msg::stream_own_window().to_owned(),
            msg::stream_own_window_hint(),
            msg::stream_bring_back(),
        )
    };
    surfaced!(
        Column::new()
            .id("stream-popped-out")
            .width(FILL)
            .height(FILL)
            .padding(WORDS_INSET)
            .spacing(8.0)
            .align_items(Alignment::Center)
            .justify(Justify::Center),
        Surface {
            radius: RADIUS_MENU,
            ..tokens.well
        }
    )
    .child(icon(Icon::PopOut, 28.0, tokens.text_muted))
    .child(text(TextRole::Title, tokens.text, &line).id("stream-popped-out-line"))
    .child(text(TextRole::Detail, tokens.text_muted, hint))
    .child(Spacer::new().height(0.0))
    .child(
        primary_button(tokens, "stream-return", Some(Icon::PopIn), bring_back)
            .ref_element(button.clone())
            .on_click(model.changes_watching(Command::ReturnStreams)),
    )
}

#[cfg(test)]
mod tests;
