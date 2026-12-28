//! How much of what may lie on the picture of a watched stream lies there
//! ([`OnPicture`]), and how large it is: arithmetic on the size of the
//! picture, without an element or a text.
//!
//! Whatever is on the canvas asks here, so the numbers of
//! `docs/design/specs/multi-streams.md` stand once.

use crate::components::diagnostics::{
    CARD_LEAST, CardShape, SHORT_CARD_LINES, SHORT_CARD_WIDTH, short_card_height,
};

/// The least cell with the large chip and the large bar, beside others.
const LARGE: (f32, f32) = (350.0, 160.0);
/// How high a cell is at the least that has a chip: on less, the chip and the
/// bar do not fit above each other.
const CHIP_FROM: f32 = 78.0;
/// The least cell with a small bar.
const SMALL_BAR_FROM: (f32, f32) = (80.0, 48.0);
/// How wide a cell with a small bar is at the least, for each of the controls
/// that give way.
const BACK_FROM: f32 = 112.0;
const OWN_WINDOW_FROM: f32 = 144.0;
const DIAGNOSTICS_FROM: f32 = 176.0;
const SLIDER_FROM: f32 = 244.0;
/// The width the chip of who shares keeps beside a card of the full size:
/// where the picture has less for a card of two columns, it has one.
const CHIP_ROOM: f32 = 240.0;
/// How high a cell is at the least for a card of the full size.
const FULL_CARD_FROM: f32 = 302.0;
/// How wide a cell is at the least for the short card, and the fewest lines
/// it is drawn with.
const SHORT_CARD_FROM: f32 = 258.0;
const FEWEST_LINES: usize = 2;

/// The sizes of what lies on a picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Sizes {
    /// The distance of all of it from the edge of the picture.
    pub(super) inset: f32,
    /// The height of the chip of who shares.
    pub(super) chip: f32,
    /// The height of the bar of controls.
    pub(super) bar: f32,
    /// The room a line in the middle keeps to the edges.
    pub(super) line_inset: f32,
}

/// The sizes on the whole screen, on a stream alone, and in a large cell.
pub(super) const LARGE_SIZES: Sizes = Sizes {
    inset: 12.0,
    chip: 34.0,
    bar: 46.0,
    line_inset: 24.0,
};
const SMALL_SIZES: Sizes = Sizes {
    inset: 6.0,
    chip: 26.0,
    bar: 36.0,
    line_inset: 12.0,
};

/// Which controls that may give way the bar has. It always has the sound and
/// the way onto the whole screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Controls {
    pub(super) back: bool,
    pub(super) slider: bool,
    pub(super) diagnostics: bool,
    pub(super) own_window: bool,
}

/// What lies on a picture of a certain size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct OnPicture {
    /// The size of the picture.
    pub(super) area: (f32, f32),
    /// The stream has the canvas or the screen for itself.
    alone: bool,
}

impl OnPicture {
    /// On a stream that has the canvas or the screen for itself: the large
    /// size, however small the window is.
    pub(super) const fn alone(area: (f32, f32)) -> Self {
        Self { area, alone: true }
    }

    /// On a stream in a cell beside others.
    pub(super) const fn beside_others(area: (f32, f32)) -> Self {
        Self { area, alone: false }
    }

    const fn is_from(self, least: (f32, f32)) -> bool {
        self.area.0 >= least.0 && self.area.1 >= least.1
    }

    pub(super) const fn is_large(self) -> bool {
        self.alone || self.is_from(LARGE)
    }

    pub(super) const fn sizes(self) -> Sizes {
        if self.is_large() {
            LARGE_SIZES
        } else {
            SMALL_SIZES
        }
    }

    /// How wide the bar is, and a row along the top.
    pub(super) fn width(self) -> f32 {
        self.area.0 - 2.0 * self.sizes().inset
    }

    pub(super) const fn has_chip(self) -> bool {
        self.area.1 >= CHIP_FROM
    }

    pub(super) fn has_bar(self) -> bool {
        self.is_from(if self.alone {
            // The first and the last button of the large one.
            let Sizes { inset, bar, .. } = LARGE_SIZES;
            (2.0 * inset + 124.0, 2.0 * inset + bar)
        } else {
            SMALL_BAR_FROM
        })
    }

    pub(super) fn controls(self) -> Controls {
        let from = |least: f32| self.is_large() || self.area.0 >= least;
        Controls {
            back: from(BACK_FROM),
            slider: from(SLIDER_FROM),
            diagnostics: from(DIAGNOSTICS_FROM),
            own_window: from(OWN_WINDOW_FROM),
        }
    }

    /// The diagnostics card, where there is room for one. The room of the bar
    /// is never a part of that: the card would change under the pointer that
    /// brings the bar.
    ///
    /// `line` is the size of the line in the middle that says why there is no
    /// picture, where there is one. It goes first: a short card that would lie
    /// over it is not drawn.
    pub(super) fn card(self, line: Option<(f32, f32)>) -> Option<CardShape> {
        let (width, height) = self.area;
        let Sizes { inset, bar, .. } = self.sizes();
        let full = CardShape::Full {
            room: (width - 2.0 * inset - CHIP_ROOM, height - 3.0 * inset - bar),
        };
        if self.alone {
            let least = (CARD_LEAST.0 + 2.0 * inset, CARD_LEAST.1 + 3.0 * inset + bar);
            return self.is_from(least).then_some(full);
        }
        let one_column = 2.0 * inset + CHIP_ROOM + CARD_LEAST.0;
        if width >= one_column && height >= FULL_CARD_FROM {
            return Some(full);
        }
        if width < SHORT_CARD_FROM {
            return None;
        }
        let room = height - 2.0 * inset - bar;
        let mut numbers = (FEWEST_LINES..=SHORT_CARD_LINES).rev();
        let lines = numbers.find(|lines| short_card_height(*lines) <= room)?;
        let covers = |line: (f32, f32)| {
            let (left, bottom) = (
                width - inset - SHORT_CARD_WIDTH,
                inset + short_card_height(lines),
            );
            left < (width + line.0) / 2.0 && bottom > (height - line.1) / 2.0
        };
        (!line.is_some_and(covers)).then_some(CardShape::Short { lines })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::diagnostics::CARD_WIDTH;

    fn cell(width: f32, height: f32) -> OnPicture {
        OnPicture::beside_others((width, height))
    }

    #[test]
    fn the_large_size_begins_at_350_by_160_and_holds_for_a_stream_alone() {
        assert_eq!(cell(350.0, 160.0).sizes(), LARGE_SIZES);
        assert_eq!(cell(349.0, 160.0).sizes(), SMALL_SIZES);
        assert_eq!(cell(350.0, 159.0).sizes(), SMALL_SIZES);
        assert_eq!(OnPicture::alone((349.0, 159.0)).sizes(), LARGE_SIZES);
    }

    #[test]
    fn the_chip_goes_under_78_and_the_bar_under_80_by_48() {
        assert!(cell(80.0, 78.0).has_chip());
        assert!(!cell(400.0, 77.0).has_chip());
        assert!(cell(80.0, 48.0).has_bar());
        assert!(!cell(79.0, 200.0).has_bar());
        assert!(!cell(200.0, 47.0).has_bar());
    }

    #[test]
    fn the_small_bar_gives_its_controls_up_in_order() {
        let has = |width| {
            let Controls {
                back,
                slider,
                diagnostics,
                own_window,
            } = cell(width, 100.0).controls();
            [back, own_window, diagnostics, slider]
        };
        for (width, controls) in [
            (349.0, [true, true, true, true]),
            (244.0, [true, true, true, true]),
            (243.0, [true, true, true, false]),
            (176.0, [true, true, true, false]),
            (175.0, [true, true, false, false]),
            (144.0, [true, true, false, false]),
            (143.0, [true, false, false, false]),
            (112.0, [true, false, false, false]),
            (111.0, [false, false, false, false]),
            (80.0, [false, false, false, false]),
        ] {
            assert_eq!(has(width), controls, "{width}");
        }
    }

    #[test]
    fn the_card_is_full_short_or_none_by_the_room_there_is() {
        let columns = |width, height| match cell(width, height).card(None) {
            Some(CardShape::Full { room }) => Some(if room.0 < CARD_WIDTH { 1 } else { 2 }),
            _ => None,
        };
        assert_eq!(columns(796.0, 302.0), Some(2));
        assert_eq!(columns(795.0, 302.0), Some(1));
        assert_eq!(columns(545.0, 302.0), Some(1));
        let short = |width, height| match cell(width, height).card(None) {
            Some(CardShape::Short { lines }) => Some(lines),
            None => Some(0),
            Some(CardShape::Full { .. }) => None,
        };
        for (width, height, lines) in [
            // One below each threshold of the full card, and of the large size.
            (544.0, 302.0, 4),
            (545.0, 301.0, 4),
            (350.0, 186.0, 4),
            (350.0, 185.0, 3),
            (350.0, 166.0, 3),
            (350.0, 165.0, 2),
            // The small size has more of the height left.
            (349.0, 164.0, 4),
            (349.0, 163.0, 3),
            (258.0, 144.0, 3),
            (258.0, 143.0, 2),
            (258.0, 124.0, 2),
            (258.0, 123.0, 0),
            (257.0, 200.0, 0),
            (400.0, 40.0, 0),
        ] {
            assert_eq!(short(width, height), Some(lines), "{width} by {height}");
        }
    }

    #[test]
    fn the_line_that_says_why_there_is_no_picture_goes_before_the_short_card() {
        let has = |(width, height), line| cell(width, height).card(Some(line)).is_some();
        let (one, two) = ((330.0, 18.0), (240.0, 36.0));
        assert!(!has((412.0, 232.0), one));
        assert!(!has((272.0, 153.0), two));
        // Four lines end 128 from the top on a large picture.
        assert!(has((412.0, 274.0), one));
        assert!(!has((412.0, 273.0), one));
        // Beside the card there is room for a line of a few words.
        assert!(has((412.0, 232.0), (20.0, 18.0)));
        assert!(!has((412.0, 232.0), (21.0, 18.0)));
        // The card of the full size stays as it is, and so does a stream alone.
        assert!(has((545.0, 302.0), (440.0, 200.0)));
        assert!(OnPicture::alone((412.0, 232.0)).card(Some(one)).is_some());
    }

    #[test]
    fn a_stream_alone_keeps_the_card_it_had() {
        let has = |width, height| OnPicture::alone((width, height)).card(None).is_some();
        assert!(has(305.0, 151.0));
        assert!(!has(304.0, 151.0));
        assert!(!has(305.0, 150.0));
    }
}
