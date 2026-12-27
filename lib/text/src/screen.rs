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

use alloc::string::String;

use draw::{Area, Color, FONT_HEIGHT, FONT_WIDTH, Picture};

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
///
/// The picture belongs to the program, which hands it over for everything that
/// draws: the screen, or the inside of a window.
pub struct TextScreen {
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
    /// The part of the picture that was drawn into since somebody has asked.
    changed: Area,
    /// The first and the last place of the text that is selected, counted row by
    /// row from the upper left corner. It is shown with the colours exchanged.
    selected: Option<(usize, usize)>,
}

impl TextScreen {
    /// Text for an empty picture of this size.
    pub fn new(picture: &Picture) -> TextScreen {
        TextScreen {
            columns: ((picture.width() / FONT_WIDTH) as usize).min(MOST_COLUMNS),
            rows: ((picture.height() / FONT_HEIGHT) as usize).min(MOST_ROWS),
            column: 0,
            row: 0,
            text: [[b' '; MOST_COLUMNS]; MOST_ROWS],
            state: State::Text,
            numbers: [0; 2],
            number_count: 0,
            changed: Area::new(0, 0, 0, 0),
            selected: None,
        }
    }

    /// The place of the character at a pixel of the picture, counted row by row.
    fn place_at(&self, x: i32, y: i32) -> usize {
        let column = (x.max(0) as u32 / FONT_WIDTH) as usize;
        let row = (y.max(0) as u32 / FONT_HEIGHT) as usize;
        row.min(self.rows.saturating_sub(1)) * self.columns
            + column.min(self.columns.saturating_sub(1))
    }

    /// Draws the places whose selection changes between two selections.
    fn draw_selection(&mut self, picture: &mut Picture, old: Option<(usize, usize)>) {
        let inside = |range: Option<(usize, usize)>, place: usize| {
            range.is_some_and(|(first, last)| (first..=last).contains(&place))
        };
        for place in 0..self.rows * self.columns {
            if inside(old, place) != inside(self.selected, place) {
                self.draw(picture, place / self.columns, place % self.columns);
            }
        }
    }

    /// Selects the text from the character at one pixel of the picture to the
    /// character at another one, row by row, in place of what was selected before.
    pub fn select(&mut self, picture: &mut Picture, from: (i32, i32), to: (i32, i32)) {
        if self.columns == 0 || self.rows == 0 {
            return;
        }
        let (from, to) = (self.place_at(from.0, from.1), self.place_at(to.0, to.1));
        let old = self.selected.replace((from.min(to), from.max(to)));
        self.draw_selection(picture, old);
    }

    /// Selects nothing any more.
    pub fn unselect(&mut self, picture: &mut Picture) {
        let old = self.selected.take();
        self.draw_selection(picture, old);
    }

    /// The text that is selected. The spaces at the end of a row are left out, and
    /// a new line starts where the selection goes on in the next row.
    pub fn selected_text(&self) -> String {
        let mut text = String::new();
        let Some((first, last)) = self.selected else {
            return text;
        };
        let last = last.min((self.rows * self.columns).saturating_sub(1));
        let mut spaces = 0;
        for place in first..=last {
            let (row, column) = (place / self.columns, place % self.columns);
            if column == 0 && place != first {
                text.push('\n');
                spaces = 0;
            }
            match self.text[row][column] {
                b' ' => spaces += 1,
                character => {
                    text.extend(core::iter::repeat_n(' ', spaces));
                    spaces = 0;
                    text.push(char::from(character));
                }
            }
        }
        text
    }

    /// How many columns and rows of text there are.
    pub fn size(&self) -> (usize, usize) {
        (self.columns, self.rows)
    }

    /// Returns the part of the picture that was drawn into since the last time,
    /// which can be empty. A program whose picture is a window tells the window
    /// service about it.
    pub fn take_changed(&mut self) -> Area {
        core::mem::replace(&mut self.changed, Area::new(0, 0, 0, 0))
    }

    fn draw(&mut self, picture: &mut Picture, row: usize, column: usize) {
        let left = (column as u32 * FONT_WIDTH) as i32;
        let top = (row as u32 * FONT_HEIGHT) as i32;
        let place = row * self.columns + column;
        let selected = self
            .selected
            .is_some_and(|(first, last)| (first..=last).contains(&place));
        let (color, behind) = if selected {
            (Color::BLACK, Color::WHITE)
        } else {
            (Color::WHITE, Color::BLACK)
        };
        picture.character(left, top, self.text[row][column], color, behind);
        let cell = Area::new(left, top, FONT_WIDTH, FONT_HEIGHT);
        self.changed = self.changed.around(&cell);
    }

    fn set(&mut self, picture: &mut Picture, row: usize, column: usize, character: u8) {
        if self.text[row][column] != character {
            self.text[row][column] = character;
            self.draw(picture, row, column);
        }
    }

    /// Draws the same text on another picture, whatever that shows: the screen
    /// after its driver has started again, or a window that is new or has another
    /// size. Text for which a smaller picture has no room is left out, and comes
    /// back on a larger one.
    pub fn draw_again(&mut self, picture: &mut Picture) {
        self.columns = ((picture.width() / FONT_WIDTH) as usize).min(MOST_COLUMNS);
        self.rows = ((picture.height() / FONT_HEIGHT) as usize).min(MOST_ROWS);
        self.row = self.row.min(self.rows.saturating_sub(1));
        self.column = self.column.min(self.columns);
        picture.fill(picture.area(), Color::BLACK);
        self.changed = picture.area();
        for row in 0..self.rows {
            for column in 0..self.columns {
                if self.text[row][column] != b' ' {
                    self.draw(picture, row, column);
                }
            }
        }
    }

    fn new_line(&mut self, picture: &mut Picture) {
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
                self.set(picture, row, column, below);
            }
        }
    }

    /// Carries out a sequence, whose last character says what it does.
    fn finish_sequence(&mut self, picture: &mut Picture, last: u8) {
        match last {
            b'H' => {
                let wanted = |number: usize| number.saturating_sub(1);
                self.row = wanted(self.numbers[0]).min(self.rows - 1);
                self.column = wanted(self.numbers[1]).min(self.columns - 1);
            }
            b'J' if self.number_count >= 1 && self.numbers[0] == 2 => {
                for row in 0..self.rows {
                    for column in 0..self.columns {
                        self.set(picture, row, column, b' ');
                    }
                }
            }
            b'K' => {
                for column in self.column..self.columns {
                    self.set(picture, self.row, column, b' ');
                }
            }
            _ => {}
        }
    }

    /// Takes a character of a sequence. Returns false if it is normal text.
    fn in_sequence(&mut self, picture: &mut Picture, character: u8) -> bool {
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
                self.finish_sequence(picture, character);
            }
        }
        true
    }

    /// Shows one more character. The byte 10 starts a new line, and the byte 8 goes
    /// back by one character, if needed to the end of the line above, and erases
    /// nothing.
    pub fn put(&mut self, picture: &mut Picture, character: u8) {
        if self.columns == 0 || self.rows == 0 || self.in_sequence(picture, character) {
            return;
        }
        match character {
            b'\n' => self.new_line(picture),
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
                    self.new_line(picture);
                }
                self.set(picture, self.row, self.column, character);
                self.column += 1;
            }
        }
    }
}
