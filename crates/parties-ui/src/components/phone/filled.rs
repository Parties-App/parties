//! A stream that fills the phone: its picture as large as it fits, which two
//! fingers bring closer, and over it for a while who shares it, who speaks,
//! and what the user needs of the controls.

use lurq::{
    app::{
        component::Component,
        ctx::Ctx,
        events::{MouseEvent, SwipeDirection, SwipeEvent},
        window::Haptic,
    },
    components::{Button, Column, Row, Stack, ZoomScroll, ZoomScrollProps},
    core::Signal,
    layout::{Alignment, layout_kind::Justify},
    node::Element,
};

use super::{
    buttons::deaf,
    camera_inset::{CameraInset, CameraInsetProps},
    controls::Switched,
    frame::{Frame, GAP, TARGET},
    navigation::Navigation,
    over_picture::{CLOSEST, Edges, chip, fitted, over_button, part, sign_of},
    own_camera::switches,
    own_room::{OwnRoom, Watched, key_of},
    parts::{Parts, Stays},
    sound_ways,
    speaker::{Speaker, speaker, unheard},
    stage::{SHAPE, watched_picture},
    stage_sound::StageSound,
    stream_volume::{StreamVolumeProps, volume_part},
    voice_strip::felt,
};
use crate::{
    commands::Command,
    components::{
        control::{Named, Said},
        icon::{Icon, icon},
        surface::FILL,
        tokens,
    },
    model::{InsetMargins, SelfState},
    msg,
    theme::{Animated, Enter, Exit, TextRole, Tokens, typography::text},
    view_model::ShellModel,
};

/// The sign before the name of who shares.
const SIGN: f32 = 18.0;
/// How much of the width the camera of the one who shares takes.
const CAMERA_SHARE: f32 = 0.22;
/// The widest the volume opens.
const VOLUME: f32 = 320.0;
/// With less room than this the chip of who shares gives way to it.
const OWNER_LEAST: f32 = 96.0;

/// The watched stream over the whole window. The caller mounts it while there
/// is one.
pub(super) struct PhoneStream;

impl Component for PhoneStream {
    type Props = Navigation;

    fn create(_ctx: &mut Ctx) -> Self {
        Self
    }

    fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
        let tokens = tokens(ctx);
        let navigation = ctx.props::<Navigation>().clone();
        let ground = Stack::new()
            .id("phone-stream-ground")
            .size(FILL, FILL)
            .background(tokens.behind_video);
        let own = OwnRoom::of(navigation.model());
        let Some(watched) = own.as_ref().and_then(OwnRoom::watched) else {
            return ground;
        };
        // Another stream begins anew: as large as it fits, with its parts.
        let (owner, source) = key_of(watched.stream);
        let key = format!("{}-{}", owner.0, source.slug());
        ground.child(ctx.mount_keyed::<Filled>(&key, navigation))
    }
}

/// One stream over the whole window.
struct Filled {
    /// What lies over the picture.
    parts: Parts,
    /// How close the picture is.
    zoom: Signal<f32>,
    speaker: Speaker,
}

impl Component for Filled {
    type Props = Navigation;

    fn create(ctx: &mut Ctx) -> Self {
        Self {
            parts: Parts::new(ctx),
            zoom: ctx.signal(1.0),
            speaker: Speaker::new(ctx),
        }
    }

    fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
        let tokens = tokens(ctx);
        let frame = Frame::of(ctx);
        let navigation = ctx.props::<Navigation>().clone();
        let model = navigation.model();
        let window = (frame.width, frame.height);
        let edges = Edges::of(&frame);
        let mut all = self
            .parts
            .heard(Stack::new().size(FILL, FILL).keeps_leaving());
        let own = OwnRoom::of(model);
        let Some(watched) = own.as_ref().and_then(OwnRoom::watched) else {
            return all;
        };
        let sound = own.as_ref().and_then(|own| StageSound::of(model, own));
        let is_open = navigation.volume().is_open_for(sound.as_ref(), true);
        let is_chosen = model.sound_menu_signal().get();
        self.parts.stay(if is_chosen {
            Some(Stays::Choosing)
        } else {
            is_open.then_some(Stays::VolumeOpen)
        });
        all = all.child(self.picture(ctx, &tokens, &navigation, &watched, window));
        let camera = watched.view.camera;
        if let Some(inset) = camera.filter(|inset| !inset.hidden) {
            let beside = TARGET + GAP;
            let props = CameraInsetProps {
                model: model.clone(),
                stream: watched.view.name(),
                corner: inset.corner,
                area: window,
                share: CAMERA_SHARE,
                margins: InsetMargins {
                    left: edges.side,
                    top: edges.top + beside,
                    right: edges.side,
                    bottom: edges.bottom + beside,
                },
            };
            let inset = Element::component::<CameraInset>(props);
            all = all.child(part("camera", (0.0, 0.0), window, inset));
        }
        let shown = self.parts.are_shown(ctx);
        let right = frame.width - edges.side - TARGET;
        let low = frame.height - edges.bottom - TARGET;
        let mic = right - GAP - TARGET;
        let me = model.me();
        let own_camera = mic - GAP - TARGET;
        // Where the row of the buttons begins.
        let buttons = if me.streams.camera { own_camera } else { mic };
        let target = (TARGET, TARGET);
        if shown {
            let row = UpperRow {
                left: edges.side,
                right,
                top: edges.top,
            };
            all = self.with_upper_row(all, &tokens, &navigation, (&watched, sound), row);
        }
        // Heard of also while it is not shown, so that a name from before
        // does not come back with the parts.
        let speaks = own.as_ref().and_then(|own| self.speaker.follow(own));
        let at = (edges.side, low);
        let room = (buttons - GAP - edges.side, TARGET);
        if me.is_unheard() {
            // It stays when the other parts go: nothing else says so here.
            let said = part("unheard", at, room, unheard(&tokens))
                .pointer_events_none()
                .entering(tokens.motion, Enter::Fade)
                .leaving(tokens.motion, Exit::Fade);
            all = all.child(said);
        } else if let Some(person) = speaks.filter(|_| shown) {
            let name = speaker(&tokens, person);
            all = all.child(self.parts.over(&tokens, "speaker", at, room, name));
        }
        if shown && me.streams.camera {
            let button =
                over_button(&tokens, tokens.accent, Icon::Camera).id("phone-stream-own-camera");
            let button =
                switches(button, model, &ctx.window(), &me, true).named(msg::room_your_camera());
            let at = (own_camera, low);
            all = all.child(self.parts.over(&tokens, "own-camera", at, target, button));
        }
        // Nobody should talk to a room that does not hear them.
        if shown || !Switched::Mic.is_on(&me) {
            let button = switch(ctx, &tokens, model, &me, Switched::Mic);
            all = all.child(self.parts.over(&tokens, "mic", (mic, low), target, button));
        }
        if shown {
            let button = switch(ctx, &tokens, model, &me, Switched::Sound);
            all = all.child(
                self.parts
                    .over(&tokens, "sound", (right, low), target, button),
            );
        }
        all
    }
}

/// Where the parts at the upper edge stand: the left edge of the first, and
/// that of the button at the right.
struct UpperRow {
    left: f32,
    right: f32,
    top: f32,
}

impl Filled {
    /// `all` with the parts at the upper edge, while they are shown: the
    /// button that shrinks the picture, the volume, and who shares in what
    /// those leave.
    fn with_upper_row(
        &self,
        all: Stack,
        tokens: &Tokens,
        navigation: &Navigation,
        (watched, sound): (&Watched<'_>, Option<StageSound>),
        UpperRow { left, right, top }: UpperRow,
    ) -> Stack {
        let model = navigation.model();
        let shrink = over_button(tokens, tokens.text, Icon::FullscreenExit)
            .id("phone-stream-shrink")
            .on_click(model.command(Command::SetStreamFullscreen(None)))
            .named(msg::control_leave_fullscreen());
        let shrink = self
            .parts
            .over(tokens, "shrink", (right, top), (TARGET, TARGET), shrink);
        let mut all = all.child(shrink.ref_element(self.parts.first()));
        let mut ends = right - GAP;
        let mut has_room = true;
        let is_open = navigation.volume().is_open_for(sound.as_ref(), true);
        if let Some(sound) = sound {
            let width = VOLUME.min(ends - left);
            let props = StreamVolumeProps {
                navigation: navigation.clone(),
                sound,
                is_filled: true,
                width,
            };
            // It is no part of `over`: a press on it opens it, and they stay
            // then. It goes with them.
            let volume = volume_part(tokens, props, (ends - width, top), Exit::Linger);
            all = all.child(volume);
            let closed = ends - TARGET - GAP;
            let open = ends - width - GAP;
            has_room = !is_open || open - left >= owner_least(watched);
            ends = if is_open && has_room { open } else { closed };
        }
        let owner = owner_that_leaves(tokens, model, watched, has_room);
        let room = (ends - left, TARGET);
        let owner = self.parts.over(tokens, "owner", (left, top), room, owner);
        // On its way out it is not pressed instead of the volume.
        all.child(owner.inert(!has_room))
    }

    /// The picture, which a tap clears of what lies over it, or covers again.
    fn picture(
        &self,
        ctx: &mut Ctx,
        tokens: &Tokens,
        navigation: &Navigation,
        watched: &Watched<'_>,
        window: (f32, f32),
    ) -> Stack {
        let model = navigation.model();
        let live = model.stream_surface(watched.stream.owner, watched.stream.source);
        let size = live.map_or(window, |live| {
            fitted((live.width() as f32, live.height() as f32), window)
        });
        // Laid out once at the size it fits the window at, and drawn larger
        // from there: the pictures stay where the graphics card has them.
        let closer = |picture: Element| {
            let props = ZoomScrollProps::new(size.0, size.1)
                .range(1.0, CLOSEST)
                .scrollbars(false)
                .zoom(self.zoom.clone());
            ZoomScroll::mount(ctx, props, picture)
        };
        let before = |still: Element| {
            let (width, height) = fitted((1.0, SHAPE), window);
            Column::new()
                .size(FILL, FILL)
                .align_items(Alignment::Center)
                .justify(Justify::Center)
                .child(Stack::new().size(width, height).child(still))
                .into()
        };
        let (zoom, shrink) = (self.zoom.clone(), model.clone());
        let (volume, toggle) = (navigation.volume().clone(), self.parts.toggle());
        watched_picture(tokens, model, watched, closer, before)
            .key("picture")
            .id("phone-stream-picture")
            .on_click(move |event: MouseEvent| {
                if !volume.fold() {
                    toggle(event);
                }
            })
            .on_swipe(move |event: SwipeEvent| {
                // A finger moves a picture that is larger.
                let whole = zoom.get_untracked() <= 1.0;
                if whole && event.fingers == 1 && event.direction == SwipeDirection::Down {
                    shrink.dispatch(Command::SetStreamFullscreen(None));
                }
            })
    }
}

/// Whether the camera of who shares was put away.
fn is_camera_hidden(watched: &Watched<'_>) -> bool {
    watched.view.camera.is_some_and(|inset| inset.hidden)
}

/// The least room [`owner_line`] is drawn in.
fn owner_least(watched: &Watched<'_>) -> f32 {
    OWNER_LEAST
        + if is_camera_hidden(watched) {
            GAP + TARGET
        } else {
            0.0
        }
}

/// [`owner_line`] while it `has_room`. With the other parts it goes slowly;
/// alone it goes, and is back, as fast as the volume opens over it.
fn owner_that_leaves(
    tokens: &Tokens,
    model: &ShellModel,
    watched: &Watched<'_>,
    has_room: bool,
) -> Row {
    let place = Row::new().flex_shrink(1.0).height(FILL).keeps_leaving();
    if !has_room {
        return place;
    }
    let line = owner_line(tokens, model, watched)
        .key("line")
        .entering(tokens.motion, Enter::Fade)
        .leaving(tokens.motion, Exit::Fade);
    place.child(line)
}

/// Who shares, and beside it the button that brings the camera back once it
/// was put away.
fn owner_line(tokens: &Tokens, model: &ShellModel, watched: &Watched<'_>) -> Row {
    let owner = chip(tokens, TARGET, 14.0, GAP)
        .id("phone-stream-owner")
        .flex_shrink(1.0)
        .child(icon(sign_of(watched.stream.source), SIGN, tokens.text))
        .child(text(TextRole::Control, tokens.text, &watched.owner.name));
    let line = Row::new()
        .flex_shrink(1.0)
        .height(FILL)
        .spacing(GAP)
        .child(owner);
    if !is_camera_hidden(watched) {
        return line;
    }
    let camera = over_button(tokens, tokens.text, Icon::Camera)
        .id("phone-stream-camera")
        .on_click(model.command(Command::SetStreamCameraShown(watched.view.name(), true)));
    line.child(camera.named(msg::control_show_camera()))
}

/// The microphone or the sound as a button on the picture.
fn switch(
    ctx: &mut Ctx,
    tokens: &Tokens,
    model: &ShellModel,
    me: &SelfState,
    what: Switched,
) -> impl Into<Element> {
    let on = what.is_on(me);
    let color = match (what, on) {
        (_, false) => tokens.danger_label,
        // As on the page of the room: a lit one says that they are heard.
        (Switched::Mic, true) if !me.is_unheard() => tokens.accent,
        (Switched::Mic | Switched::Sound, true) => tokens.text,
    };
    let button: Button = over_button(tokens, color, what.icon(me))
        .id(match what {
            Switched::Mic => "phone-stream-mic",
            Switched::Sound => "phone-stream-sound",
        })
        .switched(on);
    let button = if what.is_held(me) {
        deaf(button)
    } else {
        let window = ctx.window();
        let act = felt(model, &window, what.command(), Haptic::Selection);
        let button = button.on_click(act);
        match what {
            Switched::Mic => button,
            Switched::Sound => sound_ways::opens_ways(button, model, &window, me),
        }
    };
    match what {
        Switched::Mic => button.named(what.label()),
        Switched::Sound => button.named(&sound_ways::name_now(me)),
    }
}
