// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Turns the codes of a PS/2 keyboard into the numbers of keys. A keyboard sends
//! one code when a key goes down and another one when it comes up. The numbers are
//! those of the library `keymap`, which every kind of keyboard uses.

use keymap::key;

const RELEASED: u8 = 0x80; // This bit is set when a key comes up.
const EXTENDED: u8 = 0xe0;

/// The keys from the code 1 on, in the order of their codes: the rows of a keyboard
/// from the upper left to the lower right. 0 stands for a code without a key.
const KEYS: [u16; 0x58] = [
    key::ESCAPE,
    // The row of the digits.
    0x1e,
    0x1f,
    0x20,
    0x21,
    0x22,
    0x23,
    0x24,
    0x25,
    0x26,
    0x27,
    0x2d,
    0x2e,
    key::BACKSPACE,
    // The three rows of the letters, in the order Q W E R T Y and so on.
    key::TAB,
    0x14,
    0x1a,
    0x08,
    0x15,
    0x17,
    0x1c,
    0x18,
    0x0c,
    0x12,
    0x13,
    0x2f,
    0x30,
    key::ENTER,
    key::LEFT_CONTROL,
    0x04,
    0x16,
    0x07,
    0x09,
    0x0a,
    0x0b,
    0x0d,
    0x0e,
    0x0f,
    0x33,
    0x34,
    0x35,
    key::LEFT_SHIFT,
    0x31,
    0x1d,
    0x1b,
    0x06,
    0x19,
    0x05,
    0x11,
    0x10,
    0x36,
    0x37,
    0x38,
    key::RIGHT_SHIFT,
    // The star of the number block, and the lowest row.
    0,
    key::LEFT_ALT,
    key::SPACE,
    key::CAPS_LOCK,
    // F1 to F10.
    0x3a,
    0x3b,
    0x3c,
    0x3d,
    0x3e,
    0x3f,
    0x40,
    0x41,
    0x42,
    0x43,
    // The number block, which is not supported, and F11 and F12 behind it.
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0x44,
    0x45,
];

/// The keys that send the code for "another key follows" first, and then the code
/// of an older key.
const MORE_KEYS: [(u8, u16); 12] = [
    (0x1c, key::KEYPAD_ENTER),
    (0x1d, key::RIGHT_CONTROL),
    (0x38, key::RIGHT_ALT),
    (0x47, key::HOME),
    (0x48, key::UP),
    (0x49, key::PAGE_UP),
    (0x4b, key::LEFT),
    (0x4d, key::RIGHT),
    (0x4f, key::END),
    (0x50, key::DOWN),
    (0x51, key::PAGE_DOWN),
    (0x53, key::DELETE),
];

/// Remembers the start of a code that has two parts.
#[derive(Debug, Default)]
pub struct Decoder {
    extended: bool,
}

impl Decoder {
    /// A decoder at the start of a code.
    pub const fn new() -> Decoder {
        Decoder { extended: false }
    }

    /// Takes the next code. Returns the number of the key that it stands for, and
    /// whether the key goes down, if the code is complete and the key is known.
    pub fn decode(&mut self, code: u8) -> Option<(u16, bool)> {
        if code == EXTENDED {
            self.extended = true;
            return None;
        }
        let down = code & RELEASED == 0;
        let code = code & !RELEASED;
        let number = if self.extended {
            MORE_KEYS
                .iter()
                .find(|(its_code, _)| *its_code == code)
                .map_or(0, |(_, number)| *number)
        } else {
            let place = usize::from(code).checked_sub(1);
            place
                .and_then(|place| KEYS.get(place))
                .copied()
                .unwrap_or(0)
        };
        self.extended = false;
        (number != 0).then_some((number, down))
    }
}

/// Feeds the decoder with the codes that a real keyboard sends.
#[cfg(test)]
mod tests {
    use super::*;

    fn keys(codes: &[u8]) -> Vec<(u16, bool)> {
        let mut decoder = Decoder::new();
        codes
            .iter()
            .filter_map(|&code| decoder.decode(code))
            .collect()
    }

    #[test]
    fn down_and_up() {
        assert_eq!(keys(b"\x1e\x9e"), [(key::A, true), (key::A, false)]);
        assert_eq!(
            keys(b"\x1e\x1e"),
            [(key::A, true), (key::A, true)],
            "holding a key"
        );
        assert_eq!(
            keys(b"\x02\x0b\x10\x2c"),
            [
                (key::DIGIT_1, true),
                (key::DIGIT_0, true),
                (key::A + 16, true),
                (key::Z, true)
            ]
        );
        assert_eq!(
            keys(b"\x2a\xb6\x1d\x3a"),
            [
                (key::LEFT_SHIFT, true),
                (key::RIGHT_SHIFT, false),
                (key::LEFT_CONTROL, true),
                (key::CAPS_LOCK, true)
            ]
        );
        assert_eq!(
            keys(b"\x1c\x0e\x39\x35"),
            [
                (key::ENTER, true),
                (key::BACKSPACE, true),
                (key::SPACE, true),
                (key::SLASH, true)
            ]
        );
    }

    #[test]
    fn codes_in_two_parts() {
        assert_eq!(
            keys(b"\xe0\x48\xe0\xc8"),
            [(key::UP, true), (key::UP, false)]
        );
        assert_eq!(
            keys(b"\xe0\x1d\xe0\x53\xe0\x1c"),
            [
                (key::RIGHT_CONTROL, true),
                (key::DELETE, true),
                (key::KEYPAD_ENTER, true)
            ]
        );
        // The same codes without the first part are keys of the number block.
        assert_eq!(keys(b"\x48\x50\x1e"), [(key::A, true)]);
        // Some keyboards add shift codes around the arrow keys.
        assert_eq!(
            keys(b"\xe0\x2a\xe0\x48\xe0\xc8\xe0\xaa\x1e"),
            [(key::UP, true), (key::UP, false), (key::A, true)]
        );
    }

    #[test]
    fn unknown_codes() {
        assert_eq!(keys(b"\x00\x54\x7f\xff\xe0\x5b\xe1\x1e"), [(key::A, true)]);
    }
}
