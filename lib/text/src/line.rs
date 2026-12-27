// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! The line that is being typed: its text, the position in it, and what the screen
//! shows of it. The lines before it are kept, so that they can come back.
//!
//! The screen only knows how to print and how to go back by one place. So every
//! change prints the rest of the line again and goes back to the position.

/// The longest line that can be typed, with the byte that ends it.
pub const LONGEST_LINE: usize = 256;
/// How many earlier lines are kept.
const KEPT: usize = 8;

const BACK: [u8; 32] = [8; 32];
const SPACES: [u8; 32] = [b' '; 32];

/// Where a line shows what changes: a function that takes the bytes to show.
pub type Show<'a> = &'a mut dyn FnMut(&[u8]);

/// Shows the same byte several times.
fn repeat(show: Show, bytes: &[u8; 32], mut count: usize) {
    while count > 0 {
        let now = count.min(bytes.len());
        show(&bytes[..now]);
        count -= now;
    }
}

/// Whether a byte is inside of a character that has several bytes. All but the first
/// byte of such a character have these two highest bits.
fn inside(byte: u8) -> bool {
    byte & 0xc0 == 0x80
}

/// How many places on the screen a text takes.
fn places(text: &[u8]) -> usize {
    text.iter().filter(|byte| !inside(**byte)).count()
}

pub struct Line {
    text: [u8; LONGEST_LINE],
    length: usize,
    /// Where the next character goes, as a number of bytes.
    position: usize,
    /// The earlier lines are in a ring, and `newest` is the place of the last one.
    kept: [[u8; LONGEST_LINE]; KEPT],
    kept_lengths: [usize; KEPT],
    kept_count: usize,
    newest: usize,
    /// How many lines back the shown line is. 0 is the new one.
    back: usize,
}

impl Line {
    pub const fn new() -> Line {
        Line {
            text: [0; LONGEST_LINE],
            length: 0,
            position: 0,
            kept: [[0; LONGEST_LINE]; KEPT],
            kept_lengths: [0; KEPT],
            kept_count: 0,
            newest: 0,
            back: 0,
        }
    }

    pub fn text(&self) -> &[u8] {
        &self.text[..self.length]
    }

    fn rest(&self) -> &[u8] {
        &self.text[self.position..self.length]
    }

    /// Prints the text from the position on once more, covers places behind it that
    /// are not a part of the line any more, and goes back to the position.
    fn show_rest(&self, show: Show, gone: usize) {
        show(self.rest());
        repeat(show, &SPACES, gone);
        repeat(show, &BACK, places(self.rest()) + gone);
    }

    /// Where the character in front of the position starts.
    fn before(&self) -> usize {
        let mut start = self.position - 1;
        while start > 0 && inside(self.text[start]) {
            start -= 1;
        }
        start
    }

    /// Where the character at the position ends.
    fn after(&self) -> usize {
        let mut end = self.position + 1;
        while end < self.length && inside(self.text[end]) {
            end += 1;
        }
        end
    }

    /// Puts a character in at the position. The last place of the line stays free
    /// for the byte that ends it.
    pub fn insert(&mut self, character: char, show: Show) {
        let mut bytes = [0; 4];
        let bytes = character.encode_utf8(&mut bytes).as_bytes();
        let end = self.position + bytes.len();
        if self.length + bytes.len() >= LONGEST_LINE {
            return;
        }
        self.text.copy_within(self.position..self.length, end);
        self.text[self.position..end].copy_from_slice(bytes);
        self.length += bytes.len();
        self.position = end;
        show(bytes);
        self.show_rest(show, 0);
    }

    pub fn left(&mut self, show: Show) {
        if self.position > 0 {
            self.position = self.before();
            repeat(show, &BACK, 1);
        }
    }

    pub fn right(&mut self, show: Show) {
        if self.position < self.length {
            let end = self.after();
            show(&self.text[self.position..end]);
            self.position = end;
        }
    }

    pub fn go_to_start(&mut self, show: Show) {
        repeat(show, &BACK, places(&self.text[..self.position]));
        self.position = 0;
    }

    pub fn go_to_end(&mut self, show: Show) {
        show(self.rest());
        self.position = self.length;
    }

    /// Removes the character in front of the position.
    pub fn erase_before(&mut self, show: Show) {
        if self.position > 0 {
            self.left(show);
            self.erase_here(show);
        }
    }

    /// Removes the character at the position.
    pub fn erase_here(&mut self, show: Show) {
        if self.position < self.length {
            let end = self.after();
            self.text.copy_within(end..self.length, self.position);
            self.length -= end - self.position;
            self.show_rest(show, 1);
        }
    }

    /// Shows another text in place of the line, with the position at its end.
    fn replace(&mut self, new: &[u8], show: Show) {
        let before = places(self.text());
        self.go_to_start(show);
        self.text[..new.len()].copy_from_slice(new);
        self.length = new.len();
        self.position = new.len();
        show(new);
        let gone = before.saturating_sub(places(new));
        repeat(show, &SPACES, gone);
        repeat(show, &BACK, gone);
    }

    /// Shows the kept line that is this many lines back, or an empty line for 0.
    fn show_kept(&mut self, back: usize, show: Show) {
        self.back = back;
        if back == 0 {
            return self.replace(&[], show);
        }
        let place = (self.newest + KEPT - (back - 1)) % KEPT;
        let line = self.kept[place];
        self.replace(&line[..self.kept_lengths[place]], show);
    }

    /// Shows the line that was typed before the one that is shown.
    pub fn older(&mut self, show: Show) {
        if self.back < self.kept_count {
            self.show_kept(self.back + 1, show);
        }
    }

    /// Shows the line that was typed after the one that is shown.
    pub fn newer(&mut self, show: Show) {
        if self.back > 0 {
            self.show_kept(self.back - 1, show);
        }
    }

    /// Starts a new, empty line. What the screen shows stays as it is. With `keep`,
    /// the line that was typed can come back later, unless it is empty or the same as
    /// the one before it.
    pub fn finish(&mut self, keep: bool) {
        let same = self.kept_count > 0
            && self.kept[self.newest][..self.kept_lengths[self.newest]] == *self.text();
        if keep && self.length > 0 && !same {
            self.newest = (self.newest + 1) % KEPT;
            self.kept[self.newest] = self.text;
            self.kept_lengths[self.newest] = self.length;
            self.kept_count = (self.kept_count + 1).min(KEPT);
        }
        self.length = 0;
        self.position = 0;
        self.back = 0;
    }
}
