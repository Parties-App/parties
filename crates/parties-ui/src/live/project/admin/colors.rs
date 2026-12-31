//! The colours of the roles, on the wire and in the window.

use crate::model::RoleColor;

/// The colour each swatch of the role editor is on the wire, 0xRRGGBB.
const SWATCHES: [(RoleColor, u32); 8] = [
    (RoleColor::Amber, 0x00F5_A623),
    (RoleColor::Pink, 0x00E8_619B),
    (RoleColor::Blue, 0x004A_90E2),
    (RoleColor::Violet, 0x008E_6CEF),
    (RoleColor::Teal, 0x002B_B5A8),
    (RoleColor::Green, 0x004C_AF50),
    (RoleColor::Red, 0x00E5_484D),
    (RoleColor::Grey, 0x008A_8F98),
];

/// The colour a swatch is on the wire.
pub(in crate::live) fn wire_color(color: RoleColor) -> u32 {
    SWATCHES
        .iter()
        .find(|(swatch, _)| *swatch == color)
        .map_or(0, |(_, rgb)| *rgb)
}

/// The swatch nearest to a colour of the wire. No colour (0) is grey.
pub(in crate::live) fn role_color(rgb: u32) -> RoleColor {
    if rgb == 0 {
        return RoleColor::Grey;
    }
    let channels = |rgb: u32| [(rgb >> 16) & 0xff, (rgb >> 8) & 0xff, rgb & 0xff];
    let wanted = channels(rgb);
    SWATCHES
        .iter()
        .min_by_key(|(_, swatch)| {
            channels(*swatch)
                .iter()
                .zip(wanted)
                .map(|(a, b)| a.abs_diff(b).pow(2))
                .sum::<u32>()
        })
        .map_or(RoleColor::Grey, |(color, _)| *color)
}
