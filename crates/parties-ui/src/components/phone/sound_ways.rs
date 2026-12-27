//! Where the user hears the voice room: what the button "Sound" says of it,
//! and the sheet that a finger resting on that button opens, with a row for
//! each way there is.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use lurq::{
    app::{
        events::{MouseEvent, PointerKind, TouchEvent},
        window::{Haptic, WindowHandle},
    },
    components::{Button, Column},
    core::ElementRef,
};

use super::{
    frame::{Frame, ICON},
    rows::rests,
    sheet_parts::{chosen, group_row, grouped, sheet},
    voice_strip::is_lost,
};
use crate::{
    commands::Command,
    components::{
        control::{Grouped, HasMenu, Said},
        icon::{Icon, icon},
        surface::FILL,
    },
    model::{SelfState, SoundWay, SoundWayKind},
    msg,
    theme::{
        TextRole, Tokens,
        typography::{paragraph, text},
    },
    view_model::ShellModel,
};

/// What the sheet shows.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Shown {
    ways: Vec<SoundWay>,
    /// The sound of the user is off, whoever turned it off.
    is_off: bool,
}

impl Shown {
    /// `None` where there is nothing to choose: no room, a lost party, or one
    /// way alone.
    pub(super) fn of(model: &ShellModel) -> Option<Self> {
        let me = model.me();
        let has_choice = me.can_choose_sound_way() && !is_lost(model, &me);
        has_choice.then_some(Self {
            is_off: me.deafened || me.server_deafened,
            ways: me.sound_ways,
        })
    }
}

/// The device whose row the finger came down on. The rows move when a device
/// comes or goes, and the toolkit taps what is under the finger by then:
/// another row, or what is around them. So a finger is heard by the whole
/// sheet, and means the row it came down on.
#[derive(Clone, Debug, Default)]
pub(super) struct Landed(Arc<Mutex<Landing>>);

#[derive(Debug, Default)]
struct Landing {
    device: Option<String>,
    /// A row said so, and the sheet around it did not hear of that finger yet.
    is_new: bool,
}

impl Landed {
    fn lock(&self) -> MutexGuard<'_, Landing> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A finger came down on the row of `device`.
    fn on_the_row_of(&self, device: &str) {
        *self.lock() = Landing {
            device: Some(device.to_owned()),
            is_new: true,
        };
    }

    /// A finger came down somewhere on the sheet, which hears of it after the
    /// row does.
    fn on_the_sheet(&self) {
        let mut landing = self.lock();
        if !core::mem::take(&mut landing.is_new) {
            landing.device = None;
        }
    }

    /// The finger tapped: the device it came down on, once.
    fn taken(&self) -> Option<String> {
        self.lock().device.take()
    }
}

fn is_a_finger(event: &MouseEvent) -> bool {
    event.pointer_kind == PointerKind::Touch
}

fn icon_of(way: &SoundWay) -> Icon {
    match way.kind {
        SoundWayKind::Ear => Icon::Ear,
        SoundWayKind::Speaker => Icon::Speaker,
        SoundWayKind::Cable | SoundWayKind::Bluetooth | SoundWayKind::Other => Icon::Headphones,
    }
}

/// The icon of the sound while it is on: that of the way it really goes.
pub(super) fn icon_now(me: &SelfState) -> Icon {
    me.sound_way_used().map_or(Icon::Headphones, icon_of)
}

/// The name of the button "Sound", which says in words what its icon shows.
pub(super) fn name_now(me: &SelfState) -> String {
    match me.sound_way_used() {
        Some(way) => msg::phone_sound_with(way.label()),
        None => msg::voice_sound().to_owned(),
    }
}

/// `button`, which opens the sheet while a finger rests on it and by the menu
/// key. With one way alone it hears of neither.
pub(super) fn opens_ways(
    button: Button,
    model: &ShellModel,
    window: &WindowHandle,
    me: &SelfState,
) -> Button {
    if !me.can_choose_sound_way() {
        return button;
    }
    button
        .has_menu(model, Command::OpenSoundMenu)
        .on_long_press(rests(model, window, Command::OpenSoundMenu))
}

/// The sheet. `used` becomes the row of the way in use, and `landed` knows
/// where the finger is that presses.
pub(super) fn sound_ways(
    tokens: &Tokens,
    frame: &Frame,
    (model, window): (&ShellModel, &WindowHandle),
    shown: &Shown,
    (used, landed): (&ElementRef, &Landed),
) -> Column {
    let mut head = Column::new().width(FILL).spacing(6.0).child(
        text(TextRole::HeadingLarge, tokens.text, msg::voice_sound()).id("phone-sound-title"),
    );
    if shown.is_off {
        let said = paragraph(
            TextRole::Detail,
            tokens.text_secondary,
            msg::phone_sound_off(),
        );
        head = head.child(said.id("phone-sound-off").width(FILL));
    }
    let rows = shown.ways.iter().enumerate().map(|(place, way)| {
        let row =
            way_row(tokens, (model, window), way, landed).id(format!("phone-sound-way-{place}"));
        if way.used {
            row.ref_element(used.clone())
        } else {
            row
        }
    });
    let (comes_down, lifted) = (landed.clone(), landed.clone());
    let listed: Vec<String> = (shown.ways.iter().map(|way| way.device.clone())).collect();
    let (chooses, on) = (model.clone(), window.clone());
    sheet(frame)
        .id("phone-sound-ways")
        .on_touch_start(move |_: TouchEvent| comes_down.on_the_sheet())
        .on_click(move |event: MouseEvent| {
            if is_a_finger(&event)
                && let Some(device) = lifted.taken()
                && listed.contains(&device)
            {
                choose(&chooses, &on, device, event);
            }
        })
        .child(head)
        .child(grouped(tokens, rows).arrows())
}

fn choose(model: &ShellModel, window: &WindowHandle, device: String, event: MouseEvent) {
    window.haptic(Haptic::Selection);
    chosen(model, Command::HearRoomOn(device))(event);
}

fn way_row(
    tokens: &Tokens,
    (model, window): (&ShellModel, &WindowHandle),
    way: &SoundWay,
    landed: &Landed,
) -> Button {
    let (model, window) = (model.clone(), window.clone());
    let (landed, on) = (landed.clone(), way.device.clone());
    let device = way.device.clone();
    let sign = Some((icon_of(way), tokens.text_secondary));
    let row = group_row(tokens, sign, tokens.text, way.label())
        // The device and not its place: the list may change under a finger.
        .key(format!("way-{}", way.device))
        .radio(way.used)
        .on_touch_start(move |_: TouchEvent| landed.on_the_row_of(&on))
        .on_click(move |event: MouseEvent| {
            // A finger is heard by the sheet.
            if !is_a_finger(&event) {
                choose(&model, &window, device.clone(), event);
            }
        });
    if way.used {
        row.child(icon(Icon::Check, ICON, tokens.accent))
    } else {
        row
    }
}
