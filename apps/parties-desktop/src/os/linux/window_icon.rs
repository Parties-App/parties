//! The icon of the client's windows.
//!
//! A desktop takes the icon of a window from the desktop file its class leads
//! to. An AppImage has no such file, and a client that was only unpacked
//! neither, so the windows bring one of their own (`_NET_WM_ICON`). The class
//! is the name of the executable, `parties`, which winit takes from the
//! command line (read in 0.30.13); the desktop file of a package names it in
//! `StartupWMClass`.
//!
//! The toolkit takes one picture. The largest of the tray would be drawn
//! large and soft in a dock, so it is one of the icon of Windows, which holds
//! the same drawing.

/// The icon of the program on Windows, as `packaging/icons/make.py` makes it.
const ICO: &[u8] = include_bytes!("../../../../parties-setup/res/parties.ico");

/// The side of the picture, in pixels: a bitmap of 128 is the largest there
/// is, and large enough for the docks and switchers of the desktops.
pub const SIDE: u32 = 128;

/// The icon, [`SIDE`] pixels wide and high: rows of RGBA from the top.
#[must_use]
pub fn picture() -> Option<Vec<u8>> {
    bitmap(ICO, SIDE)
}

/// The bitmap of `side` pixels in the file `ico`, if there is one, as rows of
/// RGBA from the top.
fn bitmap(ico: &[u8], side: u32) -> Option<Vec<u8>> {
    /// The three numbers before the list of pictures.
    const HEAD: usize = 6;
    /// What the list says of one picture.
    const ENTRY: usize = 16;
    /// The header of a bitmap.
    const BITMAP_HEAD: usize = 40;

    let number = |at: usize| {
        let bytes = ico.get(at..at.checked_add(4)?)?;
        usize::try_from(u32::from_le_bytes(bytes.try_into().ok()?)).ok()
    };
    let count = usize::from(u16::from_le_bytes(ico.get(4..HEAD)?.try_into().ok()?));
    let entry = (0..count)
        .map(|index| HEAD + index * ENTRY)
        .find(|&at| ico.get(at).is_some_and(|width| u32::from(*width) == side))?;
    let start = number(entry + 12)?;
    if number(start)? != BITMAP_HEAD {
        return None;
    }
    let row = usize::try_from(side).ok()? * 4;
    let pixels = start.checked_add(BITMAP_HEAD)?;
    let pixels = ico.get(pixels..pixels.checked_add(row * row / 4)?)?;
    // The rows are from the bottom, and blue comes first.
    let mut rgba = Vec::with_capacity(pixels.len());
    for bgra in pixels
        .chunks_exact(row)
        .rev()
        .flat_map(|row| row.chunks_exact(4))
    {
        rgba.extend([bgra[2], bgra[1], bgra[0], bgra[3]]);
    }
    Some(rgba)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::os::tray_face::PICTURES;

    #[test]
    fn the_icon_is_there_and_the_right_way_round() {
        let rgba = picture().expect("it is in the file");
        assert_eq!(rgba.len(), (SIDE * SIDE * 4) as usize);
        // The same drawing as in the tray: at 48 pixels it is one picture.
        let (_, tray) = PICTURES[PICTURES.len() - 1];
        assert_eq!(bitmap(ICO, 48).as_deref(), Some(tray));
    }

    #[test]
    fn a_file_that_is_cut_has_no_icon() {
        assert_eq!(bitmap(ICO, 47), None);
        // The one of 256 pixels is not a bitmap.
        assert_eq!(bitmap(ICO, 0), None);
        for length in [0, 5, 6, 40, 1000] {
            assert_eq!(bitmap(&ICO[..length], SIDE), None, "{length}");
        }
    }
}
