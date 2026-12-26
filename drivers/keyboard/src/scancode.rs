// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Turns the codes of a keyboard into characters. A keyboard sends one code when a
//! key goes down and another one when it comes up.

const RELEASED: u8 = 0x80; // This bit is set when a key comes up.
const LEFT_SHIFT: u8 = 0x2a;
const RIGHT_SHIFT: u8 = 0x36;
const CAPS_LOCK: u8 = 0x3a;
const CONTROL: u8 = 0x1d; // The right one sends the same code as an additional key.
const EXTENDED: u8 = 0xe0;

/// A row of keys from left to right: the code of the first one, and the characters
/// without and with shift.
type Row = (u8, &'static [u8], &'static [u8]);

/// The US layout.
const ROWS: [Row; 5] = [
    (0x02, b"1234567890-=\x08\t", b"!@#$%^&*()_+\x08\t"),
    (0x10, b"qwertyuiop[]\n", b"QWERTYUIOP{}\n"),
    (0x1e, b"asdfghjkl;'`", b"ASDFGHJKL:\"~"),
    (0x2b, b"\\zxcvbnm,./", b"|ZXCVBNM<>?"),
    (0x39, b" ", b" "),
];

/// Which keys are held down or switched on. Starts with everything off.
#[derive(Debug, Default)]
pub struct Decoder {
    left_shift: bool,
    right_shift: bool,
    caps_lock: bool,
    left_control: bool,
    right_control: bool,
    /// The next code belongs to an additional key.
    extended: bool,
}

impl Decoder {
    /// A decoder for a keyboard on which no key is held down.
    pub const fn new() -> Decoder {
        Decoder {
            left_shift: false,
            right_shift: false,
            caps_lock: false,
            left_control: false,
            right_control: false,
            extended: false,
        }
    }

    /// Takes the next code. Returns the typed character if there is one. Enter is
    /// `\n` and backspace is `\x08`. A letter with the control key is the character
    /// with the number of the letter in the alphabet: 3 for C and 4 for D.
    pub fn decode(&mut self, code: u8) -> Option<char> {
        // Additional keys, such as the arrows, send this code first and then the one
        // of an older key. Only the right control key is supported.
        if code == EXTENDED {
            self.extended = true;
            return None;
        }
        if self.extended {
            self.extended = false;
            if code & !RELEASED == CONTROL {
                self.right_control = code & RELEASED == 0;
            }
            return None;
        }

        let down = code & RELEASED == 0;
        let key = code & !RELEASED;
        match key {
            CONTROL => self.left_control = down,
            LEFT_SHIFT => self.left_shift = down,
            RIGHT_SHIFT => self.right_shift = down,
            CAPS_LOCK if down => self.caps_lock = !self.caps_lock,
            CAPS_LOCK => {}
            _ if down => return self.character(key),
            _ => {}
        }
        None
    }

    fn character(&self, key: u8) -> Option<char> {
        for (first, normal, with_shift) in ROWS {
            let Some(&plain) = key.checked_sub(first).and_then(|i| normal.get(i as usize)) else {
                continue;
            };
            if (self.left_control || self.right_control) && plain.is_ascii_lowercase() {
                return Some((plain & 0x1f) as char);
            }
            // Caps lock only affects letters.
            let mut shift = self.left_shift || self.right_shift;
            if self.caps_lock && plain.is_ascii_lowercase() {
                shift = !shift;
            }
            let row = if shift { with_shift } else { normal };
            return Some(row[(key - first) as usize] as char);
        }
        None
    }
}

/// Feeds the decoder with the codes that a real keyboard sends.
#[cfg(test)]
mod tests {
    use super::*;

    fn typed(codes: &[u8]) -> String {
        let mut decoder = Decoder::new();
        codes
            .iter()
            .filter_map(|&code| decoder.decode(code))
            .collect()
    }

    #[test]
    fn plain_keys() {
        assert_eq!(typed(b"\x1e\x9e\x30\xb0"), "ab");
        assert_eq!(typed(b"\x1e\x1e\x1e\x9e"), "aaa", "holding a key");
        assert_eq!(typed(b"\x02\x03\x0b\x0c\x0d"), "120-=");
        assert_eq!(typed(b"\x10\x19\x1a\x1b\x1c"), "qp[]\n");
        assert_eq!(typed(b"\x27\x28\x29\x2b\x2c\x35\x39"), ";'`\\z/ ");
        assert_eq!(typed(b"\x0e\x0f"), "\x08\t");
    }

    #[test]
    fn shift_and_caps_lock() {
        assert_eq!(typed(b"\x2a\x1e\x9e\xaa\x1e"), "Aa", "left shift");
        assert_eq!(typed(b"\x36\x02\x28\xb6\x02"), "!\"1", "right shift");
        assert_eq!(typed(b"\x2a\x36\xaa\x1e\xb6\x1e"), "Aa", "both shift keys");
        assert_eq!(
            typed(b"\x3a\xba\x1e\x02\x2a\x1e\x02\xaa\x3a\xba\x1e"),
            "A1a!a"
        );
    }

    #[test]
    fn control_key() {
        assert_eq!(
            typed(b"\x1d\x2e\xae\x9d\x2e"),
            "\x03c",
            "left control and C"
        );
        assert_eq!(
            typed(b"\xe0\x1d\x20\xe0\x9d\x20"),
            "\x04d",
            "right control and D"
        );
        assert_eq!(typed(b"\x1d\x02\x9d"), "1", "only letters change");
    }

    #[test]
    fn keys_without_a_character() {
        // An arrow key, also with the extra shift codes that some keyboards add.
        assert_eq!(typed(b"\xe0\x48\xe0\xc8\x1e"), "a");
        assert_eq!(typed(b"\xe0\x2a\xe0\x48\xe0\xc8\xe0\xaa\x1e"), "a");
        assert_eq!(typed(b"\xe1\x1d\x45\xe1\x9d\xc5\x1e"), "a", "pause key");
        assert_eq!(typed(b"\x01\x3b\x38\x54\x7f\x00\xff\x1e"), "a");
    }
}
