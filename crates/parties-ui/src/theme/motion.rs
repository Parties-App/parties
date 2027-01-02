//! Motion: the one place where durations, easing curves and the named
//! movements of the interface are chosen.
//!
//! Components never write a duration, a curve or a keyframe themselves.
//! They name what happens ([`Enter`], [`Exit`], a named transition such as
//! [`fill`]) and the builders take it through [`Animated`].
//!
//! The toolkit has two means, and both are used:
//!
//! - a *transition* follows a value a render changed (a colour, an opacity,
//!   a transform) from where it is drawn now to where it is headed. It can
//!   be turned round at any moment, so everything that has two states
//!   (hover, a switch, a selection) uses one;
//! - a *keyframe animation* plays from the moment an element is mounted, or
//!   when it is removed (its exit), which a transition cannot do. The
//!   keyframes live in the tree, so [`install`] must be given every tree
//!   the views are mounted in. A tree that was not given them draws the
//!   same interface without the entrances.
//!
//! Nothing here delays a state change or takes input away: an entrance is
//! drawn over an element that is already there and already takes the
//! pointer, and what leaves stops taking it at once.
//!
//! # Reduced motion
//!
//! [`Motion::Reduced`] is what the system's setting or the switch on the
//! Appearance page asks for. Then nothing slides, grows or scales: what
//! lies over the window (a dialog, a menu, a notice of the stream) fades
//! in [`duration::FAST`], and what is part of the layout (a panel, a row)
//! is there, or gone, at once. Colours still blend: a blend is no motion.

use std::time::Duration;

use lurq::{
    animation::{Animation, AnimationFillMode, Transition},
    app::Tree,
    node::color::Color,
};

pub use self::animated::Animated;
pub use self::heights::{KeyRequestLines, ListRow, NoticeLines};
pub use self::keyframes::SIDE_PANEL_SLOT;
use self::keyframes::{Frames, all_keyframes};

pub(crate) mod animated;
mod heights;
mod keyframes;

/// How long things take, in milliseconds. Four steps, and no others.
///
/// A movement must be seen as one: at sixty frames a second, at thirty,
/// and when the frame after a press, which renders and lays out anew, is
/// a slow one. With the curves below no frame carries more than a fifth
/// of the way at sixty frames a second, and a first frame that took fifty
/// milliseconds carries no more than two fifths.
pub mod duration {
    /// A colour that follows the pointer, a ring, the way out of a menu.
    pub const FAST: u64 = 140;
    /// The way in of a menu, a row or a tile; a switch.
    pub const BASE: u64 = 220;
    /// The way in of a dialog, a view, a panel; a notice.
    pub const SLOW: u64 = 320;
    /// What should not be noticed going: the controls over a stream that
    /// fills the screen.
    pub const SLOWER: u64 = 480;
}

/// How long a button takes no press after its word changed where it was
/// pressed: the second half of a double click would do the opposite of the
/// first.
pub const WORD_RESTS: Duration = Duration::from_millis(duration::SLOWER);

/// The curves. A way in decelerates, a way out accelerates, and what moves
/// between two states it can return from does both.
///
/// No curve starts at its full speed. One that does (the usual "ease out",
/// and the toolkit's spring) spends half of its way in the first frames,
/// and the first frame after a press is the slowest: the element is then
/// seen nearly in place at once, which reads as no movement at all.
pub mod easing {
    use lurq::animation::Easing;

    /// Between two states: a colour, the thumb of a switch.
    pub const STANDARD: Easing = Easing::CubicBezier {
        x1: 0.4,
        y1: 0.0,
        x2: 0.2,
        y2: 1.0,
    };
    /// A way in: it gathers speed in its first frames, then settles.
    pub const ENTER: Easing = Easing::CubicBezier {
        x1: 0.3,
        y1: 0.2,
        x2: 0.2,
        y2: 1.0,
    };
    /// A way out: it gathers speed and is gone.
    pub const EXIT: Easing = Easing::CubicBezier {
        x1: 0.4,
        y1: 0.0,
        x2: 1.0,
        y2: 1.0,
    };
    /// What has weight (a dialog, a panel, a notice): quicker at first
    /// than [`ENTER`] and longer in coming to rest, without passing its
    /// end.
    pub const SPRING: Easing = Easing::CubicBezier {
        x1: 0.25,
        y1: 0.35,
        x2: 0.2,
        y2: 1.0,
    };
    /// What is thrown and comes to lie: it goes a little past its end, some
    /// five parts of a hundred of its way, and comes back. Only for what a
    /// plugin moves: nothing of the client does that.
    pub const SETTLE: Easing = Easing::CubicBezier {
        x1: 0.3,
        y1: 0.5,
        x2: 0.45,
        y2: 1.25,
    };
}

/// How much the interface moves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Motion {
    /// Everything this module describes.
    #[default]
    Full,
    /// Fades in place of movement; see the module documentation.
    Reduced,
}

impl Motion {
    /// The motion for a window whose user, or whose system, asked for less.
    pub const fn reduced_if(reduced: bool) -> Self {
        if reduced { Self::Reduced } else { Self::Full }
    }

    pub const fn is_reduced(self) -> bool {
        matches!(self, Self::Reduced)
    }

    /// The animation an element comes in with; `None` when it is there at
    /// once.
    pub fn enter(self, enter: Enter) -> Option<Animation> {
        let (frames, duration, easing) = match (self, enter) {
            (Self::Full, Enter::Fade) => (Frames::FadeIn, duration::BASE, easing::STANDARD),
            (Self::Full, Enter::Layer) => (Frames::FadeIn, duration::BASE, easing::STANDARD),
            (Self::Full, Enter::Dialog) => (Frames::PopIn, duration::SLOW, easing::SPRING),
            (Self::Full, Enter::MenuBelow) => (Frames::DropIn, duration::BASE, easing::ENTER),
            (Self::Full, Enter::MenuAbove) => (Frames::LiftIn, duration::BASE, easing::ENTER),
            (Self::Full, Enter::View) => (Frames::RiseIn, duration::SLOW, easing::ENTER),
            (Self::Full, Enter::Page) => (Frames::RiseSmallIn, duration::BASE, easing::ENTER),
            (Self::Full, Enter::Row) => (Frames::RiseSmallIn, duration::BASE, easing::ENTER),
            (Self::Full, Enter::Tile) => (Frames::TileIn, duration::BASE, easing::ENTER),
            (Self::Full, Enter::SidePanel) => (Frames::SidePanelIn, duration::SLOW, easing::SPRING),
            (Self::Full, Enter::Notice(lines)) => {
                (Frames::NoticeIn(lines), duration::SLOW, easing::SPRING)
            }
            (Self::Full, Enter::KeyRequest(lines)) => {
                (Frames::KeyRequestIn(lines), duration::SLOW, easing::SPRING)
            }
            (Self::Full, Enter::KeyRequestCard) => {
                (Frames::KeyRequestCardIn, duration::SLOW, easing::SPRING)
            }
            // The toolkit carries these two itself, for as long as
            // [`Self::carried`] says.
            (Self::Full, Enter::Sheet | Enter::StackedPage) => return None,
            // What lies over the window still fades; what is in the layout
            // is there at once.
            (
                Self::Reduced,
                Enter::Fade | Enter::Layer | Enter::Dialog | Enter::MenuBelow | Enter::MenuAbove,
            ) => (Frames::FadeIn, duration::FAST, easing::STANDARD),
            (Self::Reduced, Enter::View | Enter::Page | Enter::Sheet | Enter::StackedPage) => {
                (Frames::FadeIn, duration::FAST, easing::STANDARD)
            }
            (
                Self::Reduced,
                Enter::Row
                | Enter::Tile
                | Enter::SidePanel
                | Enter::Notice(_)
                | Enter::KeyRequest(_)
                | Enter::KeyRequestCard,
            ) => return None,
        };
        let animation = Animation::new(frames.id())
            .duration_ms(duration)
            .easing(easing);
        // What grows into the layout keeps its last pose, which is the
        // size it has without the motion: the toolkit lays an element out
        // again at the end of a run only when the run leaves a pose
        // behind, and without that the layout would stay at the last
        // step before the end, a fraction of a pixel short.
        Some(match frames {
            Frames::SidePanelIn | Frames::NoticeIn(_) | Frames::KeyRequestIn(_) => {
                animation.fill_mode(AnimationFillMode::Forwards)
            }
            _ => animation,
        })
    }

    /// The animation an element leaves with; `None` when it is gone at
    /// once.
    pub fn exit(self, exit: Exit) -> Option<Animation> {
        let (frames, duration, easing) = match (self, exit) {
            (Self::Full, Exit::Fade) => (Frames::FadeOut, duration::FAST, easing::EXIT),
            (Self::Full, Exit::Linger) => (Frames::FadeOut, duration::SLOWER, easing::STANDARD),
            (Self::Full, Exit::Layer) => (Frames::FadeOut, duration::BASE, easing::STANDARD),
            (Self::Full, Exit::Dialog) => (Frames::PopOut, duration::BASE, easing::EXIT),
            (Self::Full, Exit::MenuBelow) => (Frames::DropOut, duration::FAST, easing::EXIT),
            (Self::Full, Exit::MenuAbove) => (Frames::LiftOut, duration::FAST, easing::EXIT),
            (Self::Full, Exit::SidePanel) => {
                (Frames::SidePanelOut, duration::SLOW, easing::STANDARD)
            }
            (Self::Full, Exit::Notice(lines)) => {
                (Frames::NoticeOut(lines), duration::BASE, easing::STANDARD)
            }
            (Self::Full, Exit::Row(row)) => (Frames::RowOut(row), duration::SLOW, easing::STANDARD),
            (Self::Full, Exit::KeyRequest(lines)) => (
                Frames::KeyRequestOut(lines),
                duration::SLOW,
                easing::STANDARD,
            ),
            // As it comes in: see [`Self::enter`].
            (Self::Full, Exit::Sheet) => return None,
            (
                Self::Reduced,
                Exit::Fade
                | Exit::Layer
                | Exit::Dialog
                | Exit::MenuBelow
                | Exit::MenuAbove
                | Exit::Sheet,
            ) => (Frames::FadeOut, duration::FAST, easing::STANDARD),
            (Self::Reduced, Exit::Linger) => (Frames::FadeOut, duration::FAST, easing::STANDARD),
            (
                Self::Reduced,
                Exit::SidePanel | Exit::Notice(_) | Exit::Row(_) | Exit::KeyRequest(_),
            ) => return None,
        };
        Some(
            Animation::new(frames.id())
                .duration_ms(duration)
                .easing(easing),
        )
    }

    /// How long the toolkit takes to carry a sheet or a stacked page in or
    /// out, along its own spring: a finger can take hold of both on the way.
    /// Nothing when motion is reduced: they fade where they stand.
    pub const fn carried(self) -> Duration {
        Duration::from_millis(self.moving(duration::SLOW))
    }

    /// [`Self::carried`] for a stacked page, which the toolkit itself fades
    /// in and out where `fades`: it does when the system asks for less
    /// motion, and does not know of a user who asked only this application.
    pub const fn stacked(self, fades: bool) -> Duration {
        match self {
            Self::Reduced if fades => Duration::from_millis(duration::FAST),
            _ => self.carried(),
        }
    }

    /// How long a transition of an element's place or size takes: nothing
    /// when motion is reduced.
    const fn moving(self, millis: u64) -> u64 {
        match self {
            Self::Full => millis,
            Self::Reduced => 0,
        }
    }

    /// The thumb of a switch, the dot of a radio: it slides to its place.
    pub fn slide(self) -> Transition {
        Transition::transform()
            .duration_ms(self.moving(duration::BASE))
            .easing(easing::STANDARD)
    }
}

/// The ways an element comes in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Enter {
    /// It fades in where it is.
    Fade,
    /// The scrim of a dialog.
    Layer,
    /// A dialog: it rises and grows into place.
    Dialog,
    /// A menu or a list that hangs under what opened it.
    MenuBelow,
    /// A menu that opens upwards.
    MenuAbove,
    /// Home, Settings, a party: the view the switcher goes to.
    View,
    /// A page of Settings or of a party's settings; the middle panel.
    Page,
    /// A row that joins a list: a message, a member of a room.
    Row,
    /// A tile that joins a grid: a stream, a person of a room.
    Tile,
    /// The members panel: it takes its width.
    SidePanel,
    /// A notice of so many lines: it takes its height and comes down.
    Notice(NoticeLines),
    /// The place of the card that asks for a key, of so many lines: it takes
    /// its height from the list above.
    KeyRequest(KeyRequestLines),
    /// The card in that place: it comes up into it.
    KeyRequestCard,
    /// A sheet: it comes up from the lower edge of the window
    /// ([`Motion::carried`]).
    Sheet,
    /// A page that comes in from the side over the page it was opened from
    /// ([`Motion::carried`]).
    StackedPage,
}

/// The ways an element leaves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Exit {
    /// It fades where it is, quickly.
    Fade,
    /// It fades slowly, so as not to be noticed: the controls over a
    /// stream on the whole screen.
    Linger,
    /// The scrim of a dialog, and the dialog with it.
    Layer,
    Dialog,
    MenuBelow,
    MenuAbove,
    /// The members panel: it gives its width back.
    SidePanel,
    /// A notice of so many lines: it gives its height back, and the ones
    /// under it move up.
    Notice(NoticeLines),
    /// A row of a list: it fades and gives its height back, and the rows
    /// under it move up.
    Row(ListRow),
    /// The card that asks for a key, as [`Self::Row`].
    KeyRequest(KeyRequestLines),
    /// A sheet: it goes down again ([`Motion::carried`]).
    Sheet,
}

/// Gives `tree` the keyframes of the interface. Call it for every tree the
/// views are mounted in, before or after the mount.
pub fn install(tree: &mut Tree) {
    for keyframes in all_keyframes() {
        tree.register_keyframes(keyframes);
    }
}

// --- Named transitions. A colour that blends is no motion: these are the
// same whether motion is reduced or not. ---

/// A fill that follows the pointer or a selection.
pub fn fill() -> Transition {
    Transition::background_color()
        .duration_ms(duration::FAST)
        .easing(easing::STANDARD)
}

/// The colour of a text: every text of the interface blends from the
/// colour it had to the one it is given (a row that becomes the current
/// one, a label that is turned off), as the fills around it do.
pub fn tint() -> Transition {
    Transition::foreground()
        .duration_ms(duration::FAST)
        .easing(easing::STANDARD)
}

/// The colour of a border that follows a state.
pub fn stroke() -> Transition {
    Transition::border_color()
        .duration_ms(duration::FAST)
        .easing(easing::STANDARD)
}

/// A ring around what the keyboard is on, or around who is speaking.
pub fn ring() -> Transition {
    Transition::outline()
        .duration_ms(duration::FAST)
        .easing(easing::STANDARD)
}

/// An element that dims or shows without leaving: a pressed control, the
/// controls of a stream that has no sound.
pub fn dim() -> Transition {
    Transition::opacity()
        .duration_ms(duration::FAST)
        .easing(easing::STANDARD)
}

/// The track of a switch, a tile that is lit: a fill that changes with a
/// state and not with the pointer, a little slower than [`fill`].
pub fn state_fill() -> Transition {
    Transition::background_color()
        .duration_ms(duration::BASE)
        .easing(easing::STANDARD)
}

/// The outline of what shows a state, in step with [`state_fill`].
pub fn state_stroke() -> Transition {
    Transition::border_color()
        .duration_ms(duration::BASE)
        .easing(easing::STANDARD)
}

/// What a state shows and hides (the dot of a radio mark, the mark of a
/// check box), in step with [`state_fill`].
pub fn state_dim() -> Transition {
    Transition::opacity()
        .duration_ms(duration::BASE)
        .easing(easing::STANDARD)
}

/// A glow that comes and goes: the shadow of what is lit.
pub fn glow() -> Transition {
    Transition::box_shadow()
        .duration_ms(duration::BASE)
        .easing(easing::STANDARD)
}

/// `color` with nothing of it showing: what a fill blends from.
#[must_use]
pub fn clear(color: Color) -> Color {
    Color::new(color.r(), color.g(), color.b(), 0)
}

#[cfg(test)]
mod tests;
