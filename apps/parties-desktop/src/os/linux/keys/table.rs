//! Which key and which button of an X server is which here.

/// The keys, by the code of the server, and the virtual-key code each has
/// here. The code of the server is the one of the kernel and eight more; what
/// is at which place is in `/usr/share/X11/xkb/keycodes/evdev`. The modifiers
/// are not among them.
pub(super) const KEYS: [(u8, u32); 110] = [
    (9, 0x1B),   // Escape
    (10, 0x31),  // 1
    (11, 0x32),  // 2
    (12, 0x33),  // 3
    (13, 0x34),  // 4
    (14, 0x35),  // 5
    (15, 0x36),  // 6
    (16, 0x37),  // 7
    (17, 0x38),  // 8
    (18, 0x39),  // 9
    (19, 0x30),  // 0
    (20, 0xBD),  // -
    (21, 0xBB),  // =
    (22, 0x08),  // Backspace
    (23, 0x09),  // Tab
    (24, 0x51),  // Q
    (25, 0x57),  // W
    (26, 0x45),  // E
    (27, 0x52),  // R
    (28, 0x54),  // T
    (29, 0x59),  // Y
    (30, 0x55),  // U
    (31, 0x49),  // I
    (32, 0x4F),  // O
    (33, 0x50),  // P
    (34, 0xDB),  // [
    (35, 0xDD),  // ]
    (36, 0x0D),  // Enter
    (38, 0x41),  // A
    (39, 0x53),  // S
    (40, 0x44),  // D
    (41, 0x46),  // F
    (42, 0x47),  // G
    (43, 0x48),  // H
    (44, 0x4A),  // J
    (45, 0x4B),  // K
    (46, 0x4C),  // L
    (47, 0xBA),  // ;
    (48, 0xDE),  // '
    (49, 0xC0),  // `
    (51, 0xDC),  // \
    (52, 0x5A),  // Z
    (53, 0x58),  // X
    (54, 0x43),  // C
    (55, 0x56),  // V
    (56, 0x42),  // B
    (57, 0x4E),  // N
    (58, 0x4D),  // M
    (59, 0xBC),  // ,
    (60, 0xBE),  // .
    (61, 0xBF),  // /
    (63, 0x6A),  // * of the number pad
    (65, 0x20),  // Space
    (66, 0x14),  // Caps Lock
    (67, 0x70),  // F1
    (68, 0x71),  // F2
    (69, 0x72),  // F3
    (70, 0x73),  // F4
    (71, 0x74),  // F5
    (72, 0x75),  // F6
    (73, 0x76),  // F7
    (74, 0x77),  // F8
    (75, 0x78),  // F9
    (76, 0x79),  // F10
    (77, 0x90),  // Num Lock
    (78, 0x91),  // Scroll Lock
    (79, 0x67),  // 7 of the number pad
    (80, 0x68),  // 8 of the number pad
    (81, 0x69),  // 9 of the number pad
    (82, 0x6D),  // - of the number pad
    (83, 0x64),  // 4 of the number pad
    (84, 0x65),  // 5 of the number pad
    (85, 0x66),  // 6 of the number pad
    (86, 0x6B),  // + of the number pad
    (87, 0x61),  // 1 of the number pad
    (88, 0x62),  // 2 of the number pad
    (89, 0x63),  // 3 of the number pad
    (90, 0x60),  // 0 of the number pad
    (91, 0x6E),  // . of the number pad
    (94, 0xE2),  // the key beside the left Shift of an ISO keyboard
    (95, 0x7A),  // F11
    (96, 0x7B),  // F12
    (104, 0x0D), // Enter of the number pad
    (106, 0x6F), // / of the number pad
    (107, 0x2C), // Print Screen
    (110, 0x24), // Home
    (111, 0x26), // Up
    (112, 0x21), // Page Up
    (113, 0x25), // Left
    (114, 0x27), // Right
    (115, 0x23), // End
    (116, 0x28), // Down
    (117, 0x22), // Page Down
    (118, 0x2D), // Insert
    (119, 0x2E), // Delete
    (125, 0xBB), // = of the number pad
    (127, 0x13), // Pause
    (135, 0x5D), // Menu
    (191, 0x7C), // F13
    (192, 0x7D), // F14
    (193, 0x7E), // F15
    (194, 0x7F), // F16
    (195, 0x80), // F17
    (196, 0x81), // F18
    (197, 0x82), // F19
    (198, 0x83), // F20
    (199, 0x84), // F21
    (200, 0x85), // F22
    (201, 0x86), // F23
    (202, 0x87), // F24
];

/// The buttons of the mouse, by the number of the server, and the number each
/// has here. Four to seven are the wheel there.
pub(super) const BUTTONS: [(u8, u8); 5] = [
    (1, 1), // left
    (2, 3), // middle
    (3, 2), // right
    (8, 4), // back
    (9, 5), // forward
];
