// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Text on the screen, as a terminal shows it: characters in rows and columns, a
//! position that moves on, and lines that move up when the screen is full.
//!
//! A few sequences of characters move the position or erase text, as terminals know
//! them. Each one starts with the character 27 and "[":
//!   H       to the upper left corner, or with "ROW;COLUMN" in front to that place,
//!           both counted from 1
//!   2J      erases everything
//!   K       erases from the position to the end of the line
//! Every other sequence of this form is left out.

use draw::{Color, FONT_HEIGHT, FONT_WIDTH, Picture};

/// A larger screen shows text only in this many columns and rows.
const MOST_COLUMNS: usize = 160;
const MOST_ROWS: usize = 60;

const ESCAPE: u8 = 27;

/// Whether a sequence is arriving, and how far it has got.
enum State {
    Text,
    AfterEscape,
    InSequence,
}

/// Text in rows and columns on a picture, with a position that moves on.
pub struct TextScreen {
    picture: Picture,
    columns: usize,
    rows: usize,
    column: usize,
    row: usize,
    /// What the screen shows. Lines move up by drawing only the characters that
    /// change, and the whole text can be drawn again at any time.
    text: [[u8; MOST_COLUMNS]; MOST_ROWS],
    state: State,
    numbers: [usize; 2],
    number_count: usize,
}

impl TextScreen {
    /// Text on an empty picture.
    pub fn new(picture: Picture) -> TextScreen {
        TextScreen {
            columns: ((picture.width() / FONT_WIDTH) as usize).min(MOST_COLUMNS),
            rows: ((picture.height() / FONT_HEIGHT) as usize).min(MOST_ROWS),
            picture,
            column: 0,
            row: 0,
            text: [[b' '; MOST_COLUMNS]; MOST_ROWS],
            state: State::Text,
            numbers: [0; 2],
            number_count: 0,
        }
    }

    fn draw(&mut self, row: usize, column: usize) {
        self.picture.character(
            (column as u32 * FONT_WIDTH) as i32,
            (row as u32 * FONT_HEIGHT) as i32,
            self.text[row][column],
            Color::WHITE,
            Color::BLACK,
        );
    }

    fn set(&mut self, row: usize, column: usize, character: u8) {
        if self.text[row][column] != character {
            self.text[row][column] = character;
            self.draw(row, column);
        }
    }

    /// Draws the same text on another picture, which is empty: the screen after its
    /// driver has started again.
    pub fn draw_again(&mut self, picture: Picture) {
        self.picture = picture;
        for row in 0..self.rows {
            for column in 0..self.columns {
                if self.text[row][column] != b' ' {
                    self.draw(row, column);
                }
            }
        }
    }

    fn new_line(&mut self) {
        self.column = 0;
        if self.row + 1 < self.rows {
            self.row += 1;
            return;
        }
        for row in 0..self.rows {
            for column in 0..self.columns {
                let below = if row + 1 < self.rows {
                    self.text[row + 1][column]
                } else {
                    b' '
                };
                self.set(row, column, below);
            }
        }
    }

    /// Carries out a sequence, whose last character says what it does.
    fn finish_sequence(&mut self, last: u8) {
        match last {
            b'H' => {
                let wanted = |number: usize| number.saturating_sub(1);
                self.row = wanted(self.numbers[0]).min(self.rows - 1);
                self.column = wanted(self.numbers[1]).min(self.columns - 1);
            }
            b'J' if self.number_count >= 1 && self.numbers[0] == 2 => {
                for row in 0..self.rows {
                    for column in 0..self.columns {
                        self.set(row, column, b' ');
                    }
                }
            }
            b'K' => {
                for column in self.column..self.columns {
                    self.set(self.row, column, b' ');
                }
            }
            _ => {}
        }
    }

    /// Takes a character of a sequence. Returns false if it is normal text.
    fn in_sequence(&mut self, character: u8) -> bool {
        match (&self.state, character) {
            (State::Text, ESCAPE) => self.state = State::AfterEscape,
            (State::Text, _) => return false,
            (State::AfterEscape, ESCAPE) => {}
            (State::AfterEscape, _) => {
                self.state = if character == b'[' {
                    State::InSequence
                } else {
                    State::Text
                };
                self.numbers = [0; 2];
                self.number_count = 0;
            }
            (State::InSequence, b'0'..=b'9') => {
                self.number_count = self.number_count.max(1);
                let number = &mut self.numbers[self.number_count - 1];
                *number = (*number * 10 + usize::from(character - b'0')).min(MOST_COLUMNS);
            }
            (State::InSequence, b';') => self.number_count = 2,
            // The characters from the space to the question mark belong to the
            // inside of a sequence. Every other one ends it.
            (State::InSequence, b' '..=b'?') => {}
            (State::InSequence, _) => {
                self.state = State::Text;
                self.finish_sequence(character);
            }
        }
        true
    }

    /// Shows one more character. The byte 10 starts a new line, and the byte 8 goes
    /// back by one character, if needed to the end of the line above, and erases
    /// nothing.
    pub fn put(&mut self, character: u8) {
        if self.columns == 0 || self.rows == 0 || self.in_sequence(character) {
            return;
        }
        match character {
            b'\n' => self.new_line(),
            8 => {
                if self.column > 0 {
                    self.column -= 1;
                } else if self.row > 0 {
                    self.row -= 1;
                    self.column = self.columns - 1;
                }
            }
            character => {
                if self.column == self.columns {
                    self.new_line();
                }
                self.set(self.row, self.column, character);
                self.column += 1;
            }
        }
    }
}
