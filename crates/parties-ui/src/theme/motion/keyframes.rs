//! The keyframes of the interface: the poses each named movement goes through.

use lurq::{
    animation::{AnimatableProperty, Keyframes, KeyframesId},
    node::transform::Transform2D,
};

use super::{KeyRequestLines, ListRow, NoticeLines};
use crate::theme::metrics::{PANEL_GAP, SIDE_PANEL_WIDTH};

/// Distances and scales of the movements, in logical pixels.
mod travel {
    /// A view or a dialog rises this far into place.
    pub(super) const VIEW: f32 = 10.0;
    /// A page, a row or a menu moves this far.
    pub(super) const SMALL: f32 = 6.0;
    /// A dialog and a menu grow from this scale; a tile from the second.
    pub(super) const POP: f32 = 0.96;
    pub(super) const TILE: f32 = 0.94;
    /// A notice comes down from this far above its place.
    pub(super) const NOTICE: f32 = 8.0;
    /// The card that asks for a key comes up from this far below its.
    pub(super) const KEY_REQUEST: f32 = 8.0;
}

/// The keyframes the tree is given, by name.
#[derive(Clone, Copy)]
pub(super) enum Frames {
    FadeIn,
    FadeOut,
    RiseIn,
    RiseSmallIn,
    PopIn,
    PopOut,
    DropIn,
    DropOut,
    LiftIn,
    LiftOut,
    TileIn,
    SidePanelIn,
    SidePanelOut,
    NoticeIn(NoticeLines),
    NoticeOut(NoticeLines),
    RowOut(ListRow),
    KeyRequestCardIn,
    KeyRequestIn(KeyRequestLines),
    KeyRequestOut(KeyRequestLines),
}

/// The ids of this module's keyframes start here, clear of what a host
/// might register for itself.
const FIRST_ID: u16 = 0x5000;

impl Frames {
    pub(super) const fn id(self) -> KeyframesId {
        let offset = match self {
            Self::FadeIn => 0,
            Self::FadeOut => 1,
            Self::RiseIn => 2,
            Self::RiseSmallIn => 3,
            Self::PopIn => 4,
            Self::PopOut => 5,
            Self::DropIn => 6,
            Self::DropOut => 7,
            Self::LiftIn => 8,
            Self::LiftOut => 9,
            Self::TileIn => 10,
            Self::SidePanelIn => 11,
            Self::SidePanelOut => 12,
            Self::NoticeIn(lines) => 16 + lines as u16,
            Self::NoticeOut(lines) => 24 + lines as u16,
            Self::RowOut(row) => 32 + row as u16,
            Self::KeyRequestCardIn => 13,
            Self::KeyRequestIn(lines) => 40 + lines as u16,
            Self::KeyRequestOut(lines) => 48 + lines as u16,
        };
        KeyframesId::new(FIRST_ID + offset)
    }
}

/// A pose of an element: how visible, where, how large.
#[derive(Clone, Copy)]
struct Pose {
    opacity: f32,
    /// Moved by so much, in logical pixels.
    shift: (f32, f32),
    scale: f32,
    width: Option<f32>,
    height: Option<f32>,
}

/// The element as it rests.
const REST: Pose = Pose {
    opacity: 1.0,
    shift: (0.0, 0.0),
    scale: 1.0,
    width: None,
    height: None,
};

/// The element not there.
const GONE: Pose = Pose {
    opacity: 0.0,
    ..REST
};

const fn shifted(pose: Pose, x: f32, y: f32) -> Pose {
    Pose {
        shift: (x, y),
        ..pose
    }
}

const fn scaled(pose: Pose, scale: f32) -> Pose {
    Pose { scale, ..pose }
}

const fn wide(pose: Pose, width: f32) -> Pose {
    Pose {
        width: Some(width),
        ..pose
    }
}

const fn high(pose: Pose, height: f32) -> Pose {
    Pose {
        height: Some(height),
        ..pose
    }
}

/// Keyframes from `from` to `to`. A pose that moves or scales sets the
/// transform in both frames, so the two interpolate.
fn frames(id: KeyframesId, from: Pose, to: Pose) -> Keyframes {
    frames_through(id, from, None, to)
}

/// Keyframes from `from` to `to`, by way of a pose at a part of the time.
fn frames_through(
    id: KeyframesId,
    from: Pose,
    between: Option<(f32, Pose)>,
    to: Pose,
) -> Keyframes {
    let transformed = |pose: &Pose| pose.shift != (0.0, 0.0) || pose.scale != 1.0;
    let moves = transformed(&from) || transformed(&to);
    let frame = move |pose: Pose| {
        move |frame: &mut lurq::animation::KeyframeBuilder| {
            frame.set(AnimatableProperty::Opacity, pose.opacity);
            if moves {
                frame.set(
                    AnimatableProperty::Transform,
                    Transform2D::scale_uniform(pose.scale)
                        .then(&Transform2D::translate(pose.shift.0, pose.shift.1)),
                );
            }
            if let Some(width) = pose.width {
                frame.set(AnimatableProperty::Width, width);
            }
            if let Some(height) = pose.height {
                frame.set(AnimatableProperty::Height, height);
            }
        }
    };
    let keyframes = Keyframes::new(id).frame(0.0, frame(from));
    match between {
        Some((at, pose)) => keyframes.frame(at, frame(pose)),
        None => keyframes,
    }
    .frame(1.0, frame(to))
}

/// The part of its way out at which a row of a list has faded and begins
/// to give its place back: longer than a view or a panel takes to fade.
const ROW_FADED: f32 = 0.45;

/// The width the members panel takes with the gap that parts it from the
/// panel beside it.
pub const SIDE_PANEL_SLOT: f32 = SIDE_PANEL_WIDTH + PANEL_GAP;

/// What is `height` high fades in its place, and only then is the place given
/// back. (When a panel or a view leaves, lurq plays the exits of all that is
/// in it: a row that gave its place back from the first frame squeezed every
/// list of a view on its way out. By the time these move, what holds them has
/// faded.)
fn fades_then_closes(name: Frames, height: f32) -> Keyframes {
    let faded = (ROW_FADED, high(GONE, height));
    frames_through(name.id(), high(REST, height), Some(faded), high(GONE, 0.0))
}

/// Every keyframe animation of the interface.
pub(super) fn all_keyframes() -> Vec<Keyframes> {
    let pop = scaled(shifted(GONE, 0.0, travel::VIEW), travel::POP);
    let mut all = vec![
        frames(Frames::FadeIn.id(), GONE, REST),
        frames(Frames::FadeOut.id(), REST, GONE),
        frames(Frames::RiseIn.id(), shifted(GONE, 0.0, travel::VIEW), REST),
        frames(
            Frames::RiseSmallIn.id(),
            shifted(GONE, 0.0, travel::SMALL),
            REST,
        ),
        frames(Frames::PopIn.id(), pop, REST),
        frames(Frames::PopOut.id(), REST, scaled(GONE, travel::POP)),
        frames(
            Frames::DropIn.id(),
            scaled(shifted(GONE, 0.0, -travel::SMALL), travel::POP),
            REST,
        ),
        frames(
            Frames::DropOut.id(),
            REST,
            shifted(GONE, 0.0, -travel::SMALL / 2.0),
        ),
        frames(
            Frames::LiftIn.id(),
            scaled(shifted(GONE, 0.0, travel::SMALL), travel::POP),
            REST,
        ),
        frames(
            Frames::LiftOut.id(),
            REST,
            shifted(GONE, 0.0, travel::SMALL / 2.0),
        ),
        frames(Frames::TileIn.id(), scaled(GONE, travel::TILE), REST),
        frames(
            Frames::SidePanelIn.id(),
            wide(GONE, 0.0),
            wide(REST, SIDE_PANEL_SLOT),
        ),
        frames(
            Frames::SidePanelOut.id(),
            wide(REST, SIDE_PANEL_SLOT),
            wide(GONE, 0.0),
        ),
        frames(
            Frames::KeyRequestCardIn.id(),
            shifted(GONE, 0.0, travel::KEY_REQUEST),
            REST,
        ),
    ];
    for lines in NoticeLines::ALL {
        let slot = lines.slot_height();
        all.push(frames(
            Frames::NoticeIn(lines).id(),
            high(shifted(GONE, 0.0, -travel::NOTICE), 0.0),
            high(REST, slot),
        ));
        all.push(frames(
            Frames::NoticeOut(lines).id(),
            high(REST, slot),
            high(GONE, 0.0),
        ));
    }
    for row in ListRow::ALL {
        all.push(fades_then_closes(Frames::RowOut(row), row.slot_height()));
    }
    for lines in KeyRequestLines::ALL {
        let slot = lines.slot_height();
        let opens = Frames::KeyRequestIn(lines).id();
        all.push(frames(opens, high(REST, 0.0), high(REST, slot)));
        all.push(fades_then_closes(Frames::KeyRequestOut(lines), slot));
    }
    all
}
