//! The menu's key by the numbers that a system without Windows has for it: for the mod that waits for it before it touches the game
//! (vigil-dll's wait.rs). Later the game itself says which keys are held.

use crate::game::hookless::lwjgl_key;
pub use vigil_ui::widgets::key_name;

/// LWJGL 2's number of a key, and Linux' own where it is another one.
const LINUX: &[(i32, u8)] = &[
    (100, 183), // F13 to F15
    (101, 184),
    (102, 185),
    (156, 96), // Enter of the number pad
    (157, 97),
    (181, 98),
    (183, 99),
    (184, 100),
    (197, 119),
    (199, 102),
    (200, 103),
    (201, 104),
    (203, 105),
    (205, 106),
    (207, 107),
    (208, 108),
    (209, 109),
    (210, 110),
    (211, 111),
    (219, 125),
    (220, 126),
];

/// X11's number of the key that has this one on Windows: Linux' own and 8. The first 88 are as they were on the first PCs, for LWJGL 2 too.
pub fn x11_key(vk: i32) -> Option<u8> {
    let key = lwjgl_key(vk)?;
    let linux =
        LINUX.iter().find(|k| k.0 == key).map(|k| k.1).or_else(|| u8::try_from(key).ok().filter(|k| *k <= 88))?;
    Some(linux + 8)
}

/// Windows' number of a key, a Mac's.
const MAC: &[(i32, u16)] = &[
    (0x41, 0),   // A
    (0x42, 11),  // B
    (0x43, 8),   // C
    (0x44, 2),   // D
    (0x45, 14),  // E
    (0x46, 3),   // F
    (0x47, 5),   // G
    (0x48, 4),   // H
    (0x49, 34),  // I
    (0x4A, 38),  // J
    (0x4B, 40),  // K
    (0x4C, 37),  // L
    (0x4D, 46),  // M
    (0x4E, 45),  // N
    (0x4F, 31),  // O
    (0x50, 35),  // P
    (0x51, 12),  // Q
    (0x52, 15),  // R
    (0x53, 1),   // S
    (0x54, 17),  // T
    (0x55, 32),  // U
    (0x56, 9),   // V
    (0x57, 13),  // W
    (0x58, 7),   // X
    (0x59, 16),  // Y
    (0x5A, 6),   // Z
    (0x30, 29),  // 0
    (0x31, 18),  // 1
    (0x32, 19),  // 2
    (0x33, 20),  // 3
    (0x34, 21),  // 4
    (0x35, 23),  // 5
    (0x36, 22),  // 6
    (0x37, 26),  // 7
    (0x38, 28),  // 8
    (0x39, 25),  // 9
    (0x70, 122), // F1
    (0x71, 120), // F2
    (0x72, 99),  // F3
    (0x73, 118), // F4
    (0x74, 96),  // F5
    (0x75, 97),  // F6
    (0x76, 98),  // F7
    (0x77, 100), // F8
    (0x78, 101), // F9
    (0x79, 109), // F10
    (0x7A, 103), // F11
    (0x7B, 111), // F12
    (0x7C, 105), // F13
    (0x7D, 107), // F14
    (0x7E, 113), // F15
    (0x7F, 106), // F16
    (0x80, 64),  // F17
    (0x81, 79),  // F18
    (0x82, 80),  // F19
    (0x83, 90),  // F20
    (0x60, 82),  // number pad 0
    (0x61, 83),  // number pad 1
    (0x62, 84),  // number pad 2
    (0x63, 85),  // number pad 3
    (0x64, 86),  // number pad 4
    (0x65, 87),  // number pad 5
    (0x66, 88),  // number pad 6
    (0x67, 89),  // number pad 7
    (0x68, 91),  // number pad 8
    (0x69, 92),  // number pad 9
    (0x08, 51),  // Backspace
    (0x09, 48),  // Tab
    (0x0D, 36),  // Return
    (0x14, 57),  // Caps Lock
    (0x1B, 53),  // Escape
    (0x20, 49),  // Space
    (0x21, 116), // Page Up
    (0x22, 121), // Page Down
    (0x23, 119), // End
    (0x24, 115), // Home
    (0x25, 123), // Left
    (0x26, 126), // Up
    (0x27, 124), // Right
    (0x28, 125), // Down
    (0x2D, 114), // Insert, Help
    (0x2E, 117), // Delete
    (0x5B, 55),  // Command
    (0x5C, 54),  // right Command
    (0x6A, 67),  // number pad *
    (0x6B, 69),  // +
    (0x6D, 78),  // -
    (0x6E, 65),  // .
    (0x6F, 75),  // /
    (0x90, 71),  // Clear
    (0xA0, 56),  // Shift
    (0xA1, 60),  // right Shift
    (0xA2, 59),  // Control
    (0xA3, 62),  // right Control
    (0xA4, 58),  // Option
    (0xA5, 61),  // right Option
    (0xBA, 41),  // ;
    (0xBB, 24),  // =
    (0xBC, 43),  // ,
    (0xBD, 27),  // -
    (0xBE, 47),  // .
    (0xBF, 44),  // /
    (0xC0, 50),  // `
    (0xDB, 33),  // [
    (0xDC, 42),  // \
    (0xDD, 30),  // ]
    (0xDE, 39),  // '
];

/// The Mac's number of the key that has this one on Windows.
pub fn mac_key(vk: i32) -> Option<u16> {
    MAC.iter().find(|k| k.0 == vk).map(|k| k.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn right_shift_and_some_others() {
        let both = |vk| (x11_key(vk), mac_key(vk));
        assert_eq!(both(0xA1), (Some(62), Some(60)), "Right Shift");
        assert_eq!(both(0xA3), (Some(105), Some(62)), "Right Ctrl");
        assert_eq!(both(0x2D), (Some(118), Some(114)), "Insert");
        assert_eq!(both(0x56), (Some(55), Some(9)), "V");
        assert_eq!(both(0x7B), (Some(96), Some(111)), "F12");
        assert_eq!(both(0x07), (None, None), "no key");
    }
}
