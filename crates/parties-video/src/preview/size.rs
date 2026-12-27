//! How large a preview picture is.

/// The longer side of the largest preview picture, in pixels: the width of
/// one that is wider than high. See the [module documentation](super).
pub const PREVIEW_MAX_WIDTH: u32 = 1280;

/// The shorter side of the largest preview picture, in pixels: the height
/// of one that is wider than high.
pub const PREVIEW_MAX_HEIGHT: u32 = 720;

/// The size of the preview of a picture of `width` x `height`: inside
/// [`PREVIEW_MAX_WIDTH`] x [`PREVIEW_MAX_HEIGHT`], or inside that box turned
/// when the picture is higher than wide; the aspect kept (to the nearest
/// even pixel), both sides even, never larger than the picture.
/// `None` for a picture with a side below two pixels.
#[must_use]
pub fn preview_size(width: u32, height: u32) -> Option<(u32, u32)> {
    if width < 2 || height < 2 {
        return None;
    }
    let even = |side: u64| -> u32 { u32::try_from((side & !1).max(2)).unwrap_or(u32::MAX - 1) };
    let (w, h) = (u64::from(width), u64::from(height));
    let (long, short) = (u64::from(PREVIEW_MAX_WIDTH), u64::from(PREVIEW_MAX_HEIGHT));
    let (box_w, box_h) = if h > w { (short, long) } else { (long, short) };
    if w <= box_w && h <= box_h {
        return Some((even(w), even(h)));
    }
    // The other side, rounded to the nearest even number: twice the
    // rounded half.
    let scaled = |side: u64, num: u64, den: u64| ((side * num + den) / (2 * den)) * 2;
    Some(if w * box_h >= h * box_w {
        // Wider than the box: the width fills it.
        (even(box_w), even(scaled(h, box_w, w)))
    } else {
        (even(scaled(w, box_h, h)), even(box_h))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_preview_fits_the_box_with_its_aspect() {
        // 4K and 1440p: 16:9 fills the box.
        assert_eq!(preview_size(3840, 2160), Some((1280, 720)));
        assert_eq!(preview_size(2560, 1440), Some((1280, 720)));
        // Ultrawide: the width fills it.
        assert_eq!(preview_size(3440, 1440), Some((1280, 536)));
        assert_eq!(preview_size(5120, 1440), Some((1280, 360)));
        // Portrait: the box is turned. A phone's camera stays as it is.
        assert_eq!(preview_size(720, 1280), Some((720, 1280)));
        assert_eq!(preview_size(1080, 1920), Some((720, 1280)));
        assert_eq!(preview_size(2160, 3840), Some((720, 1280)));
        // Narrower than the turned box: the height fills it. Wider: the width.
        assert_eq!(preview_size(1080, 2340), Some((590, 1280)));
        assert_eq!(preview_size(1200, 1600), Some((720, 960)));
        // A square is not upright.
        assert_eq!(preview_size(1000, 1000), Some((720, 720)));
        // 16:10 and 4:3: the height.
        assert_eq!(preview_size(2560, 1600), Some((1152, 720)));
        assert_eq!(preview_size(1600, 1200), Some((960, 720)));
        // Odd sides are made even.
        assert_eq!(preview_size(3839, 2159), Some((1280, 720)));
        assert_eq!(preview_size(1366, 768), Some((1280, 720)));
        // A picture inside the box is not enlarged.
        assert_eq!(preview_size(1280, 720), Some((1280, 720)));
        assert_eq!(preview_size(640, 360), Some((640, 360)));
        assert_eq!(preview_size(1023, 575), Some((1022, 574)));
        assert_eq!(preview_size(3, 3), Some((2, 2)));
        // Nothing of a line.
        assert_eq!(preview_size(1, 720), None);
        assert_eq!(preview_size(1280, 0), None);
        // A side far outside any capture still fits.
        assert_eq!(preview_size(u32::MAX, 2), Some((1280, 2)));
        assert_eq!(preview_size(2, u32::MAX), Some((2, 1280)));
    }

    #[test]
    fn every_preview_size_is_inside_the_box_and_keeps_the_aspect() {
        for (width, height) in [
            (3840, 2160),
            (3440, 1440),
            (1080, 1920),
            (1080, 2340),
            (1365, 767),
            (7680, 4320),
            (2048, 1080),
            (1281, 721),
        ] {
            let (w, h) = preview_size(width, height).expect("a size");
            assert!(w.max(h) <= PREVIEW_MAX_WIDTH && w.min(h) <= PREVIEW_MAX_HEIGHT);
            assert_eq!(w > h, width > height, "never turned");
            assert!(w <= width && h <= height, "never enlarged");
            assert!(w.is_multiple_of(2) && h.is_multiple_of(2), "even");
            let aspect = f64::from(width) / f64::from(height);
            let kept = f64::from(w) / f64::from(h);
            // Within the two pixels rounding to even may cost.
            assert!(
                (kept - aspect).abs() <= aspect * 2.0 / f64::from(w.min(h)),
                "{width}x{height} -> {w}x{h}"
            );
        }
    }
}
