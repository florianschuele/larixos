// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Turns keys into characters (D16). A driver for a keyboard reports which key goes
//! down and which one comes up, by the number of the key. What a key means depends on
//! the layout of the keyboard and on the keys that are held down with it, and that is
//! decided here, in the program that reads the keys.
//!
//! The numbers of the keys are those of the USB standard for keyboards, whatever
//! kind of keyboard it is. They name places on the keyboard: the key with the number
//! of "Q" is the first letter key of the upper row, also where the layout puts
//! another letter there.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

/// The numbers of the keys that this library or a driver names.
pub mod key {
    /// The letter keys follow each other in the order of the alphabet of the US
    /// layout, from this one on.
    pub const A: u16 = 0x04;
    /// See [`A`].
    pub const Z: u16 = 0x1d;
    /// The digit keys of the upper row follow each other from this one on. The last
    /// one is the key for 0.
    pub const DIGIT_1: u16 = 0x1e;
    /// See [`DIGIT_1`].
    pub const DIGIT_0: u16 = 0x27;
    /// Ends a line.
    pub const ENTER: u16 = 0x28;
    /// Leaves something, or starts a sequence of characters.
    pub const ESCAPE: u16 = 0x29;
    /// Removes the character in front of the position.
    pub const BACKSPACE: u16 = 0x2a;
    /// To the next column.
    pub const TAB: u16 = 0x2b;
    /// The widest key.
    pub const SPACE: u16 = 0x2c;
    /// The keys for signs follow each other from this one on: minus, equals, the two
    /// brackets, backslash, a key that US keyboards do not have, semicolon, quote,
    /// grave accent, comma, full stop and slash.
    pub const MINUS: u16 = 0x2d;
    /// The last key for a sign, see [`MINUS`].
    pub const SLASH: u16 = 0x38;
    /// Switches between small and capital letters, until it is pressed again.
    pub const CAPS_LOCK: u16 = 0x39;
    /// The function keys follow each other from this one on, up to F12.
    pub const F1: u16 = 0x3a;
    /// Switches between putting characters in and writing over them.
    pub const INSERT: u16 = 0x49;
    /// To the start of the line.
    pub const HOME: u16 = 0x4a;
    /// One page up.
    pub const PAGE_UP: u16 = 0x4b;
    /// Removes the character at the position.
    pub const DELETE: u16 = 0x4c;
    /// To the end of the line.
    pub const END: u16 = 0x4d;
    /// One page down.
    pub const PAGE_DOWN: u16 = 0x4e;
    /// The arrow keys.
    pub const RIGHT: u16 = 0x4f;
    /// See [`RIGHT`].
    pub const LEFT: u16 = 0x50;
    /// See [`RIGHT`].
    pub const DOWN: u16 = 0x51;
    /// See [`RIGHT`].
    pub const UP: u16 = 0x52;
    /// The Enter key of the number block.
    pub const KEYPAD_ENTER: u16 = 0x58;
    /// The keys that change what other keys mean, the left ones and the right ones.
    pub const LEFT_CONTROL: u16 = 0xe0;
    /// See [`LEFT_CONTROL`].
    pub const LEFT_SHIFT: u16 = 0xe1;
    /// See [`LEFT_CONTROL`].
    pub const LEFT_ALT: u16 = 0xe2;
    /// See [`LEFT_CONTROL`].
    pub const RIGHT_CONTROL: u16 = 0xe4;
    /// See [`LEFT_CONTROL`].
    pub const RIGHT_SHIFT: u16 = 0xe5;
    /// See [`LEFT_CONTROL`].
    pub const RIGHT_ALT: u16 = 0xe6;
}

/// The keys that have no character of their own. Each of them becomes a character
/// from the range that Unicode leaves to private use, so that everything a person
/// types is a sequence of characters.
pub const UP: char = '\u{e001}';
/// See [`UP`].
pub const DOWN: char = '\u{e002}';
/// See [`UP`].
pub const LEFT: char = '\u{e003}';
/// See [`UP`].
pub const RIGHT: char = '\u{e004}';
/// To the start of the line.
pub const HOME: char = '\u{e005}';
/// To the end of the line.
pub const END: char = '\u{e006}';
/// Removes the character at the position, where backspace removes the one in front
/// of it.
pub const DELETE: char = '\u{e007}';

/// What the keys for characters mean: for each key from the one for "A" to the one
/// for the slash, the character without and with the shift key.
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    plain: &'static [u8],
    shifted: &'static [u8],
}

impl Layout {
    /// The layout of keyboards in the United States.
    pub const US: Layout = Layout {
        plain: b"abcdefghijklmnopqrstuvwxyz1234567890\n\x1b\x08\t -=[]\\\0;'`,./",
        shifted: b"ABCDEFGHIJKLMNOPQRSTUVWXYZ!@#$%^&*()\n\x1b\x08\t _+{}|\0:\"~<>?",
    };
}

/// Follows which keys are held down or switched on, and turns the others into
/// characters. Starts with everything off.
#[derive(Clone, Copy, Debug)]
pub struct Keyboard {
    layout: Layout,
    shift: [bool; 2],
    control: [bool; 2],
    caps_lock: bool,
}

impl Keyboard {
    /// A keyboard with this layout, on which no key is held down.
    pub const fn new(layout: Layout) -> Keyboard {
        Keyboard {
            layout,
            shift: [false; 2],
            control: [false; 2],
            caps_lock: false,
        }
    }

    /// Takes a key that goes down or comes up. Returns the character that was typed
    /// with it, if there is one: Enter is the character 10 and backspace the
    /// character 8, a letter with the control key is the character with the number
    /// of the letter in the alphabet, and the keys without a character are the
    /// constants of this library. A key that is held down arrives again and again.
    pub fn press(&mut self, number: u16, down: bool) -> Option<char> {
        match number {
            key::LEFT_SHIFT => self.shift[0] = down,
            key::RIGHT_SHIFT => self.shift[1] = down,
            key::LEFT_CONTROL => self.control[0] = down,
            key::RIGHT_CONTROL => self.control[1] = down,
            key::CAPS_LOCK if down => self.caps_lock = !self.caps_lock,
            _ if down => return self.character(number),
            _ => {}
        }
        None
    }

    fn character(&self, number: u16) -> Option<char> {
        match number {
            key::UP => return Some(UP),
            key::DOWN => return Some(DOWN),
            key::LEFT => return Some(LEFT),
            key::RIGHT => return Some(RIGHT),
            key::HOME => return Some(HOME),
            key::END => return Some(END),
            key::DELETE => return Some(DELETE),
            key::KEYPAD_ENTER => return Some('\n'),
            _ => {}
        }
        let place = usize::from(number.checked_sub(key::A)?);
        let plain = *self.layout.plain.get(place)?;
        if plain == 0 {
            return None;
        }
        if (self.control[0] || self.control[1]) && plain.is_ascii_lowercase() {
            return Some((plain & 0x1f) as char);
        }
        // Caps lock only affects letters.
        let mut shift = self.shift[0] || self.shift[1];
        if self.caps_lock && plain.is_ascii_lowercase() {
            shift = !shift;
        }
        let row = if shift {
            self.layout.shifted
        } else {
            self.layout.plain
        };
        Some(row[place] as char)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Presses keys one after the other. A number with the highest bit set stands
    /// for a key that comes up.
    fn typed(keys: &[u16]) -> String {
        const UP_BIT: u16 = 0x8000;
        let mut keyboard = Keyboard::new(Layout::US);
        keys.iter()
            .filter_map(|&key| keyboard.press(key & !UP_BIT, key & UP_BIT == 0))
            .collect()
    }

    const UP_BIT: u16 = 0x8000;

    #[test]
    fn plain_keys() {
        assert_eq!(typed(&[key::A, key::A | UP_BIT, key::A + 1]), "ab");
        assert_eq!(typed(&[key::A, key::A, key::A]), "aaa", "holding a key");
        assert_eq!(
            typed(&[key::DIGIT_1, key::DIGIT_1 + 1, key::DIGIT_0]),
            "120"
        );
        assert_eq!(typed(&[key::Z, key::ENTER, key::SPACE, key::TAB]), "z\n \t");
        assert_eq!(typed(&[key::MINUS, key::MINUS + 1, key::SLASH]), "-=/");
        assert_eq!(typed(&[key::BACKSPACE, key::KEYPAD_ENTER]), "\x08\n");
    }

    #[test]
    fn shift_and_caps_lock() {
        let (left, right) = (key::LEFT_SHIFT, key::RIGHT_SHIFT);
        assert_eq!(typed(&[left, key::A, left | UP_BIT, key::A]), "Aa");
        assert_eq!(
            typed(&[right, key::DIGIT_1, key::SLASH, right | UP_BIT]),
            "!?"
        );
        assert_eq!(
            typed(&[left, right, left | UP_BIT, key::A, right | UP_BIT, key::A]),
            "Aa",
            "both shift keys"
        );
        let caps = key::CAPS_LOCK;
        assert_eq!(
            typed(&[
                caps,
                caps | UP_BIT,
                key::A,
                key::DIGIT_1,
                left,
                key::A,
                caps,
                key::A
            ]),
            "A1aA"
        );
    }

    #[test]
    fn control_key() {
        let control = key::LEFT_CONTROL;
        assert_eq!(
            typed(&[control, key::A + 2, control | UP_BIT, key::A + 2]),
            "\x03c"
        );
        assert_eq!(typed(&[key::RIGHT_CONTROL, key::A + 3]), "\x04");
        assert_eq!(typed(&[control, key::DIGIT_1]), "1", "only letters change");
    }

    #[test]
    fn keys_without_a_character() {
        let all = [
            key::UP,
            key::DOWN,
            key::LEFT,
            key::RIGHT,
            key::HOME,
            key::END,
            key::DELETE,
        ];
        let expected: String = [UP, DOWN, LEFT, RIGHT, HOME, END, DELETE].iter().collect();
        assert_eq!(typed(&all), expected);
        assert_eq!(
            typed(&[key::F1, key::INSERT, key::LEFT_ALT, 0x32, 0x200, key::A]),
            "a"
        );
    }
}
