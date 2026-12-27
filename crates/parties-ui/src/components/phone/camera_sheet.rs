//! The sheet the camera is turned on from: the user sees themselves first, and
//! nobody else does. Where the camera cannot be used it says why instead.

use std::sync::{Mutex, PoisonError};

use lurq::{
    app::{
        component::Component,
        ctx::Ctx,
        window::{Haptic, WindowHandle},
    },
    components::{Button, Column, Row, Spacer, Stack},
    core::{ElementRef, Signal},
    images::ImageData,
    layout::{Alignment, layout_kind::Justify},
    node::Element,
};

use super::{
    buttons::{WIDE, able, wide_button},
    frame::{Frame, GAP},
    just_came::Lately,
    over_picture::over_button,
    own_camera::as_seen,
    sheet_parts::{SPACE, sheet, sheet_room},
    voice_strip::felt,
};
use crate::{
    commands::Command,
    components::{
        control::{Named, Role, Said},
        icon::{Icon, icon},
        surface::{FILL, surfaced},
        tokens,
        waits::turning_ring,
    },
    model::{OwnCamera, OwnPicture},
    msg,
    theme::{
        Surface, TextRole, Tokens,
        tokens::{RADIUS_BLOCK, RADIUS_CHIP},
        typography::{paragraph, text},
    },
    view_model::ShellModel,
};

/// The highest and the least the picture is where the phone is held upright.
const PICTURE: (f32, f32) = (380.0, 160.0);
/// How high both halves are in a low window, unless the words need more.
const HALVES: f32 = 244.0;
/// "Start camera" and "Cancel".
const BUTTONS: f32 = 2.0 * WIDE + GAP;
/// The words at the usual size of the texts, before they are measured.
const WORDS: f32 = 74.0;
/// What lies on the picture keeps this to its edges.
const EDGE: f32 = 8.0;
const CHIP: f32 = 28.0;
const RING: f32 = 28.0;
const SIGN: f32 = 28.0;

#[derive(Clone, PartialEq)]
pub(super) struct CameraSheetProps {
    pub(super) model: ShellModel,
    pub(super) frame: Frame,
    /// The room everyone in which will see the camera.
    pub(super) room: String,
    pub(super) own: OwnCamera,
}

pub(super) struct CameraSheet {
    /// How high the words are: the picture has what they leave.
    words: ElementRef,
    words_height: Signal<f32>,
    /// The last picture there was: it stays while the camera is turned, and
    /// while the sheet goes down.
    last: Mutex<Option<ImageData>>,
    /// There is something to start only just now.
    can_start: Lately,
}

impl Component for CameraSheet {
    type Props = CameraSheetProps;

    fn create(ctx: &mut Ctx) -> Self {
        let words = ctx.element_ref();
        let words_height = ctx.signal(WORDS);
        let height = words_height.clone();
        words.observe_rect_before_paint(move |rect| {
            if rect.height > 0.0 && height.get_untracked() != rect.height {
                height.set(rect.height);
            }
        });
        Self {
            words,
            words_height,
            last: Mutex::default(),
            can_start: Lately::new(ctx),
        }
    }

    fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
        let tokens = tokens(ctx);
        let window = ctx.window();
        let props = ctx.props::<CameraSheetProps>().clone();
        let live = self.picture(&props);
        let is_seen = props.own.picture == OwnPicture::Running && live.is_some();
        let can_start = is_seen && !props.own.turning;
        // Another button may have stood there, and its second tap would send
        // what nobody has looked at yet.
        let can_start = !self.can_start.came_to_be(can_start) && can_start;
        match props.own.picture {
            OwnPicture::Refused => says_why(&tokens, &props, Why::Refused),
            OwnPicture::Failed => says_why(&tokens, &props, Why::Failed),
            OwnPicture::Off | OwnPicture::Starting | OwnPicture::Running => {
                self.shows_picture(&tokens, &window, &props, (live, can_start))
            }
        }
    }
}

impl CameraSheet {
    /// What there is to see of the camera.
    fn picture(&self, props: &CameraSheetProps) -> Option<ImageData> {
        let model = &props.model;
        let surface = model.camera_preview_surface();
        // On its way out the sheet is still what it was when it was open.
        let is_open = model.camera_menu().is_some();
        // The surface of a camera that failed stays until there is another.
        let runs = props.own.turning || props.own.picture == OwnPicture::Running;
        let now = surface.filter(|_| runs);
        let mut last = self.last.lock().unwrap_or_else(PoisonError::into_inner);
        if now.is_some() || !runs {
            last.clone_from(&now);
        }
        if is_open && !props.own.turning {
            now
        } else {
            last.clone()
        }
    }

    fn shows_picture(
        &self,
        tokens: &Tokens,
        window: &WindowHandle,
        props: &CameraSheetProps,
        (live, can_start): (Option<ImageData>, bool),
    ) -> Column {
        let words = words(tokens, &props.room).ref_element(self.words.clone());
        let buttons = Buttons {
            label: msg::camera_start(),
            glyph: Some(Icon::Camera),
            id: "phone-camera-start",
            command: Command::StartCamera,
            is_able: can_start,
        }
        .over_cancel(tokens, &props.model);
        let picture = picture(tokens, window, props, live);
        let (words_height, room) = (self.words_height.get(), sheet_room(&props.frame));
        let content = sheet(&props.frame).id("phone-camera-sheet");
        if props.frame.low {
            let least = words_height + SPACE + BUTTONS;
            let height = least.max(HALVES.min(room));
            let said = Column::new()
                .flex(1.0)
                .height(FILL)
                .child(words)
                .child(Spacer::new().flex(1.0))
                .child(buttons);
            return content.child(
                Row::new()
                    .width(FILL)
                    .height(height)
                    .spacing(SPACE)
                    .child(picture.flex(1.0).height(FILL))
                    .child(said),
            );
        }
        let (most, least) = PICTURE;
        let height = (room - words_height - BUTTONS - 2.0 * SPACE).clamp(least, most);
        content
            .child(words)
            .child(picture.width(FILL).height(height))
            .child(buttons)
    }
}

/// What the camera is turned on for, and who will see it.
fn words(tokens: &Tokens, room: &str) -> Column {
    let line = |role, color, said: &str, id: &str| paragraph(role, color, said).id(id).width(FILL);
    Column::new()
        .width(FILL)
        .spacing(4.0)
        .child(line(
            TextRole::HeadingLarge,
            tokens.text,
            msg::camera_title(),
            "phone-camera-title",
        ))
        .child(line(
            TextRole::Body,
            tokens.text_secondary,
            &msg::camera_everyone_sees(room),
            "phone-camera-room",
        ))
        .child(line(
            TextRole::Caption,
            tokens.text_muted,
            &msg::share_still(room),
            "phone-camera-still",
        ))
}

/// The user as the others will see them, for them alone.
fn picture(
    tokens: &Tokens,
    window: &WindowHandle,
    props: &CameraSheetProps,
    live: Option<ImageData>,
) -> Stack {
    let own = props.own;
    let place = Stack::new()
        .id("phone-camera-preview")
        .rounded(RADIUS_BLOCK)
        .clip()
        .background(tokens.behind_video);
    let Some(live) = live else {
        return place.child(opening(tokens));
    };
    let seen = as_seen(live, own)
        .id("phone-camera-picture")
        .role(Role::Image)
        .called(msg::phone_camera_only_you());
    // It grows with a larger text.
    let alone = surfaced!(
        Row::new()
            .min_height(CHIP)
            .padding_horizontal(10.0)
            .align_items(Alignment::Center),
        Surface {
            radius: RADIUS_CHIP,
            ..tokens.overlay_chip
        }
    );
    let alone = alone.id("phone-camera-alone").child(text(
        TextRole::Caption,
        tokens.text,
        msg::phone_camera_only_you(),
    ));
    let mut foot = Row::new()
        .size(FILL, FILL)
        .padding(EDGE)
        .spacing(EDGE)
        .align_items(Alignment::End)
        .child(alone)
        .child(Spacer::new().flex(1.0));
    if let Some(other) = own.other {
        let turn = over_button(tokens, tokens.text, Icon::CameraRotate).id("phone-camera-turn");
        let act = felt(
            &props.model,
            window,
            Command::SelectCamera(other),
            Haptic::Selection,
        );
        foot = foot.child(able(turn, !own.turning, act).named(msg::phone_turn_camera()));
    }
    place.child(seen).child(foot)
}

/// The camera is being opened, and the system may ask whether it may be.
fn opening(tokens: &Tokens) -> Column {
    let words = text(
        TextRole::Control,
        tokens.text,
        msg::video_preview_starting(),
    );
    Column::new()
        .id("phone-camera-opening")
        .size(FILL, FILL)
        .align_items(Alignment::Center)
        .justify(Justify::Center)
        .spacing(12.0)
        .child(turning_ring(tokens, RING))
        .child(words)
}

/// What a sheet about the camera is for, and the way out under it.
struct Buttons {
    label: &'static str,
    glyph: Option<Icon>,
    id: &'static str,
    command: Command,
    is_able: bool,
}

impl Buttons {
    fn over_cancel(self, tokens: &Tokens, model: &ShellModel) -> Column {
        let (accent, plain) = (
            (tokens.send, tokens.on_accent),
            (tokens.control, tokens.text),
        );
        let first: Button = wide_button(tokens, accent, self.glyph, self.label).id(self.id);
        let cancel = wide_button(tokens, plain, None, msg::common_cancel())
            .id("phone-camera-cancel")
            .on_click(model.command(Command::CloseCameraMenu));
        Column::new()
            .width(FILL)
            .spacing(GAP)
            .child(able(first, self.is_able, model.command(self.command)))
            .child(cancel)
    }
}

/// Why there is no picture.
#[derive(Clone, Copy)]
enum Why {
    /// The user does not let Parties use the camera.
    Refused,
    /// It does not open.
    Failed,
}

/// The sheet that says why the camera cannot be used, and what helps.
fn says_why(tokens: &Tokens, props: &CameraSheetProps, why: Why) -> Column {
    let (title, hint, label, id, command) = match why {
        Why::Refused => (
            msg::phone_camera_refused(),
            msg::phone_camera_refused_hint(),
            msg::phone_open_settings(),
            "phone-camera-settings",
            Command::OpenPhoneSettings,
        ),
        Why::Failed => (
            msg::phone_camera_failed(),
            msg::phone_camera_failed_hint(),
            msg::common_try_again(),
            "phone-camera-again",
            Command::RefreshCameras,
        ),
    };
    let words = Column::new()
        .width(FILL)
        .spacing(4.0)
        .child(
            paragraph(TextRole::HeadingLarge, tokens.text, title)
                .id("phone-camera-why")
                .width(FILL),
        )
        .child(
            paragraph(TextRole::Body, tokens.text_secondary, hint)
                .id("phone-camera-why-hint")
                .width(FILL),
        );
    let buttons = Buttons {
        label,
        glyph: None,
        id,
        command,
        is_able: true,
    };
    sheet(&props.frame)
        .id("phone-camera-sheet")
        .child(icon(Icon::CameraOff, SIGN, tokens.idle))
        .child(words)
        .child(buttons.over_cancel(tokens, &props.model))
}
