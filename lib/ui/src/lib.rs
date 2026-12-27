// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! The parts of a window (D16): labels, buttons, fields for one line of text,
//! places for a longer text, and lists.
//!
//! A program says once which parts its window has and where they are. After that,
//! it hands every event of the window to [`Ui::event`], which changes the parts and
//! tells what the person has done: pressed a button, ended a line in a field, or
//! chosen an entry of a list. [`Ui::draw`] then draws the parts that look different
//! now, and only those.
//!
//! One field or one place for text has the keys at a time: the first one, until a
//! click chooses another one. Ctrl+C copies the text of a field, or the line of a
//! longer text in which the cursor is. Ctrl+V adds the text that was copied last,
//! in whichever window.

#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use draw::{Area, Color, FONT_HEIGHT, FONT_WIDTH, Picture, Typeface};
use keymap::{Keyboard, Layout};
use window::{Error, Event, Window};

const BACKGROUND: Color = Color::new(50, 50, 60);
const BUTTON: Color = Color::new(60, 90, 150);
const MARKED: Color = Color::new(100, 140, 210);
const FIELD: Color = Color::new(20, 20, 20);
const LIST: Color = Color::BLACK;
const CHOSEN: Color = Color::new(60, 90, 150);

const ENTER: char = '\n';
const BACKSPACE: char = '\x08';
/// What the keys give for Ctrl+C and Ctrl+V.
const COPY: char = '\x03';
const PASTE: char = '\x16';
/// The first of the characters that stand for keys without a character.
const FIRST_SPECIAL: char = '\u{e000}';
const LEFT_BUTTON: u32 = 1;
/// Shows where the next character of a field goes.
const CURSOR: char = '_';

/// Stands for a part of a window. [`Ui`] returns it when the part is added.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Id(usize);

/// What the person has done with a part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// A click on this button.
    Pressed(Id),
    /// Enter in this field.
    Entered(Id),
    /// A click on the entry with this number in this list, counted from 0.
    Chosen(Id, usize),
}

enum Kind {
    Label,
    Button,
    Field,
    /// A text of several lines that can be changed. The cursor is in front of the
    /// character with the number `column` of the line `row`, and the line `first`
    /// is the first one that is visible.
    Text {
        lines: Vec<String>,
        row: usize,
        column: usize,
        first: usize,
    },
    List {
        entries: Vec<String>,
        chosen: Option<usize>,
    },
}

struct Part {
    area: Area,
    /// What a label and a button show, and what a field contains.
    text: String,
    kind: Kind,
    /// A button that stands out from the others, see [`Ui::mark`].
    marked: bool,
    /// Its text is always in the fixed font, see [`Ui::keep_columns`].
    columns: bool,
    /// It looks different from what was drawn last.
    changed: bool,
}

/// The parts of one window.
pub struct Ui {
    parts: Vec<Part>,
    /// The field that gets the keys.
    focus: Option<usize>,
    keys: Keyboard,
    /// The buttons of the mouse that were held down at its last event.
    buttons: u32,
    /// Nothing is drawn yet, or the window is new: the background is missing too.
    empty: bool,
    /// The font with outlines for labels, buttons and lists, once the window
    /// service was asked whether this system uses it. Text that is typed is
    /// always in the fixed font, in which a click finds its character easily.
    face: Option<Option<Typeface>>,
}

impl Default for Ui {
    fn default() -> Ui {
        Ui::new()
    }
}

/// Where the character with this number starts in a line, or where the line ends.
fn offset(line: &str, column: usize) -> usize {
    line.char_indices()
        .nth(column)
        .map_or(line.len(), |(at, _)| at)
}

/// The start of the last characters of a text that fit into a width.
fn tail(text: &str, width: u32) -> &str {
    let room = (width / FONT_WIDTH) as usize;
    let skipped = text.chars().count().saturating_sub(room);
    let start = text
        .char_indices()
        .nth(skipped)
        .map_or(text.len(), |(at, _)| at);
    &text[start..]
}

impl Ui {
    /// A window without parts.
    pub fn new() -> Ui {
        Ui {
            parts: Vec::new(),
            focus: None,
            keys: Keyboard::new(Layout::US),
            buttons: 0,
            empty: true,
            face: None,
        }
    }

    fn add(&mut self, area: Area, text: &str, kind: Kind) -> Id {
        self.parts.push(Part {
            area,
            text: String::from(text),
            kind,
            marked: false,
            columns: false,
            changed: true,
        });
        Id(self.parts.len() - 1)
    }

    /// Adds a text that only stands there.
    pub fn label(&mut self, area: Area, text: &str) -> Id {
        self.add(area, text, Kind::Label)
    }

    /// Adds a button with a text on it.
    pub fn button(&mut self, area: Area, text: &str) -> Id {
        self.add(area, text, Kind::Button)
    }

    /// Adds an empty field for one line of text. The first field gets the keys.
    pub fn field(&mut self, area: Area) -> Id {
        let id = self.add(area, "", Kind::Field);
        self.focus.get_or_insert(id.0);
        id
    }

    /// Adds an empty place for a text of several lines. The first field or place
    /// for text gets the keys.
    pub fn text_area(&mut self, area: Area) -> Id {
        let kind = Kind::Text {
            lines: vec![String::new()],
            row: 0,
            column: 0,
            first: 0,
        };
        let id = self.add(area, "", kind);
        self.focus.get_or_insert(id.0);
        id
    }

    /// The whole text of a place for text. Every line ends with the character 10.
    pub fn content(&self, id: Id) -> String {
        let mut text = String::new();
        if let Some(Kind::Text { lines, .. }) = self.parts.get(id.0).map(|part| &part.kind) {
            for line in lines {
                text.push_str(line);
                text.push(ENTER);
            }
        }
        text
    }

    /// Gives a place for text another text. The cursor goes to its start.
    pub fn set_content(&mut self, id: Id, text: &str) {
        if let Some(part) = self.parts.get_mut(id.0)
            && let Kind::Text {
                lines,
                row,
                column,
                first,
            } = &mut part.kind
        {
            *lines = text.lines().map(String::from).collect();
            if lines.is_empty() {
                lines.push(String::new());
            }
            (*row, *column, *first) = (0, 0, 0);
            part.changed = true;
        }
    }

    /// Adds an empty list, which shows one entry in each line.
    pub fn list(&mut self, area: Area) -> Id {
        let kind = Kind::List {
            entries: Vec::new(),
            chosen: None,
        };
        self.add(area, "", kind)
    }

    /// The text of a label or a button, or what a field contains.
    pub fn text(&self, id: Id) -> &str {
        self.parts.get(id.0).map_or("", |part| part.text.as_str())
    }

    /// Gives a label or a button another text, or a field another content.
    pub fn set_text(&mut self, id: Id, text: &str) {
        if let Some(part) = self.parts.get_mut(id.0) {
            part.text = String::from(text);
            part.changed = true;
        }
    }

    /// Lets a label or a list always use the fixed font, in which all characters
    /// are equally wide: for text in columns, which line up only then.
    pub fn keep_columns(&mut self, id: Id) {
        if let Some(part) = self.parts.get_mut(id.0) {
            part.columns = true;
            part.changed = true;
        }
    }

    /// Lets a button stand out from the others, or not any more: the one that
    /// stands for what is chosen at the moment.
    pub fn mark(&mut self, id: Id, marked: bool) {
        if let Some(part) = self.parts.get_mut(id.0)
            && part.marked != marked
        {
            part.marked = marked;
            part.changed = true;
        }
    }

    /// Adds an entry at the end of a list.
    pub fn add_entry(&mut self, id: Id, text: &str) {
        if let Some(part) = self.parts.get_mut(id.0)
            && let Kind::List { entries, .. } = &mut part.kind
        {
            entries.push(String::from(text));
            part.changed = true;
        }
    }

    /// Gives a list other entries. The entry that was chosen stays chosen if there
    /// is still one with its number.
    pub fn set_entries(&mut self, id: Id, new: Vec<String>) {
        if let Some(part) = self.parts.get_mut(id.0)
            && let Kind::List { entries, chosen } = &mut part.kind
            && *entries != new
        {
            *chosen = chosen.filter(|chosen| *chosen < new.len());
            *entries = new;
            part.changed = true;
        }
    }

    /// The number of the entry of a list that is chosen, counted from 0.
    pub fn chosen(&self, id: Id) -> Option<usize> {
        match &self.parts.get(id.0)?.kind {
            Kind::List { chosen, .. } => *chosen,
            _ => None,
        }
    }

    /// The entry of a list with this number, counted from 0.
    pub fn entry(&self, id: Id, number: usize) -> Option<&str> {
        match &self.parts.get(id.0)?.kind {
            Kind::List { entries, .. } => entries.get(number).map(String::as_str),
            _ => None,
        }
    }

    /// Takes a character that was typed into a text of several lines.
    fn typed_into_text(part: &mut Part, character: char, window: &Window) -> Result<(), Error> {
        let Kind::Text {
            lines,
            row,
            column,
            first,
        } = &mut part.kind
        else {
            return Ok(());
        };
        let length = |line: &String| line.chars().count();
        match character {
            COPY => {
                window.copy(&lines[*row])?;
                return Ok(());
            }
            PASTE => {
                for character in window.paste()?.chars() {
                    Self::insert(lines, row, column, character);
                }
            }
            BACKSPACE if *column > 0 => {
                *column -= 1;
                let at = offset(&lines[*row], *column);
                lines[*row].remove(at);
            }
            // At the start of a line, the line joins the one above it.
            BACKSPACE if *row > 0 => {
                let line = lines.remove(*row);
                *row -= 1;
                *column = length(&lines[*row]);
                lines[*row].push_str(&line);
            }
            keymap::LEFT => *column = column.saturating_sub(1),
            keymap::RIGHT => *column = (*column + 1).min(length(&lines[*row])),
            keymap::UP => *row = row.saturating_sub(1),
            keymap::DOWN => *row = (*row + 1).min(lines.len() - 1),
            keymap::HOME => *column = 0,
            keymap::END => *column = length(&lines[*row]),
            character if character == ENTER || (character >= ' ' && character < FIRST_SPECIAL) => {
                Self::insert(lines, row, column, character);
            }
            _ => return Ok(()),
        }
        *column = (*column).min(length(&lines[*row]));
        // The line with the cursor is always visible.
        let visible = (part.area.height / FONT_HEIGHT).max(1) as usize;
        *first = (*first).clamp((*row + 1).saturating_sub(visible), *row);
        part.changed = true;
        Ok(())
    }

    /// Puts a character where the cursor is. The character 10 starts a new line.
    fn insert(lines: &mut Vec<String>, row: &mut usize, column: &mut usize, character: char) {
        let at = offset(&lines[*row], *column);
        if character == ENTER {
            let rest = lines[*row].split_off(at);
            *row += 1;
            *column = 0;
            lines.insert(*row, rest);
        } else if character >= ' ' {
            lines[*row].insert(at, character);
            *column += 1;
        }
    }

    /// Takes a character that was typed, for the part that has the keys.
    fn typed(&mut self, character: char, window: &Window) -> Result<Option<Action>, Error> {
        let Some((focus, part)) = self
            .focus
            .and_then(|focus| Some((focus, self.parts.get_mut(focus)?)))
        else {
            return Ok(None);
        };
        if matches!(part.kind, Kind::Text { .. }) {
            Self::typed_into_text(part, character, window)?;
            return Ok(None);
        }
        match character {
            ENTER => return Ok(Some(Action::Entered(Id(focus)))),
            BACKSPACE => {
                part.text.pop();
            }
            COPY => {
                window.copy(&part.text)?;
                return Ok(None);
            }
            PASTE => {
                // A field has one line.
                let pasted = window.paste()?;
                part.text.extend(pasted.chars().take_while(|&c| c >= ' '));
            }
            character if character >= ' ' && character < FIRST_SPECIAL => {
                part.text.push(character);
            }
            _ => return Ok(None),
        }
        part.changed = true;
        Ok(None)
    }

    /// Takes a click at a place of the inside of the window.
    fn clicked(&mut self, x: i32, y: i32) -> Option<Action> {
        let hit = self
            .parts
            .iter()
            .position(|part| part.area.contains(x, y))?;
        let part = &mut self.parts[hit];
        match &mut part.kind {
            Kind::Label => None,
            Kind::Button => Some(Action::Pressed(Id(hit))),
            Kind::Field => {
                // The field that had the keys loses its cursor.
                let before = self.focus.replace(hit);
                for changed in [before, Some(hit)].into_iter().flatten() {
                    if let Some(part) = self.parts.get_mut(changed) {
                        part.changed = true;
                    }
                }
                None
            }
            Kind::Text {
                lines,
                row,
                column,
                first,
            } => {
                // The cursor goes to the character that was clicked.
                let line = *first + ((y - part.area.top) as u32 / FONT_HEIGHT) as usize;
                *row = line.min(lines.len() - 1);
                let wanted = ((x - part.area.left) as u32 / FONT_WIDTH) as usize;
                *column = wanted.min(lines[*row].chars().count());
                let before = self.focus.replace(hit);
                for changed in [before, Some(hit)].into_iter().flatten() {
                    if let Some(part) = self.parts.get_mut(changed) {
                        part.changed = true;
                    }
                }
                None
            }
            Kind::List { entries, chosen } => {
                let number = ((y - part.area.top) as u32 / FONT_HEIGHT) as usize;
                if number >= entries.len() {
                    return None;
                }
                *chosen = Some(number);
                part.changed = true;
                Some(Action::Chosen(Id(hit), number))
            }
        }
    }

    /// Takes something that has happened to the window. Returns what the person
    /// has done with a part, if anything. The window is needed for copying text.
    pub fn event(&mut self, event: Event, window: &Window) -> Result<Option<Action>, Error> {
        match event {
            Event::Key { number, down } => match self.keys.press(number, down) {
                Some(character) => self.typed(character, window),
                None => Ok(None),
            },
            Event::Mouse { x, y, buttons } => {
                let pressed = buttons & !self.buttons & LEFT_BUTTON != 0;
                self.buttons = buttons;
                Ok(if pressed { self.clicked(x, y) } else { None })
            }
            Event::DrawAgain => {
                self.empty = true;
                Ok(None)
            }
            Event::Close | Event::Active(_) | Event::Windows => Ok(None),
        }
    }

    /// Draws the parts that look different from what the window shows, and lets
    /// the screen show them.
    pub fn draw(&mut self, window: &mut Window) -> Result<(), Error> {
        let fixed = window.fixed_font();
        let face = self.face.get_or_insert_with(|| match fixed {
            true => None,
            false => Typeface::new(FONT_HEIGHT),
        });
        let picture = window.picture();
        let mut shown = Area::new(0, 0, 0, 0);
        if self.empty {
            picture.fill(picture.area(), BACKGROUND);
            shown = picture.area();
        }
        for (number, part) in self.parts.iter_mut().enumerate() {
            if !part.changed && !self.empty {
                continue;
            }
            part.changed = false;
            shown = shown.around(&part.area);
            picture.limit_to(part.area);
            let face = face.as_mut().filter(|_| !part.columns);
            Self::draw_part(picture, part, self.focus == Some(number), face);
            picture.limit_to_all();
        }
        self.empty = false;
        if shown.is_empty() {
            return Ok(());
        }
        window.show_part(shown)
    }

    /// Writes a text in the font with outlines if there is one, and in the fixed
    /// font otherwise.
    fn write(
        picture: &mut Picture,
        face: &mut Option<&mut Typeface>,
        place: (i32, i32),
        text: &str,
        behind: Color,
    ) {
        match face {
            Some(face) => {
                picture.smooth_text(face, place.0, place.1, text, Color::WHITE, behind);
            }
            None => picture.text(place.0, place.1, text, Color::WHITE, behind),
        }
    }

    fn draw_part(
        picture: &mut Picture,
        part: &Part,
        has_keys: bool,
        mut face: Option<&mut Typeface>,
    ) {
        let Area {
            left, top, width, ..
        } = part.area;
        match &part.kind {
            Kind::Label => {
                picture.fill(part.area, BACKGROUND);
                Self::write(picture, &mut face, (left, top), &part.text, BACKGROUND);
            }
            Kind::Button => {
                let color = if part.marked { MARKED } else { BUTTON };
                picture.fill(part.area, color);
                // The text stands in the middle of the height, one character from
                // the left edge.
                let down = part.area.height.saturating_sub(FONT_HEIGHT) / 2;
                let text_left = left + FONT_WIDTH as i32;
                let place = (text_left, top + down as i32);
                Self::write(picture, &mut face, place, &part.text, color);
            }
            Kind::Field => {
                picture.fill(part.area, FIELD);
                let mut text = part.text.clone();
                if has_keys {
                    text.push(CURSOR);
                }
                // Of a text that is too long, the end is visible.
                picture.text(left, top, tail(&text, width), Color::WHITE, FIELD);
            }
            Kind::Text {
                lines,
                row,
                column,
                first,
            } => {
                picture.fill(part.area, FIELD);
                let visible = (part.area.height / FONT_HEIGHT) as usize;
                for (place, line) in lines.iter().enumerate().skip(*first).take(visible) {
                    let line_top = top + ((place - first) as u32 * FONT_HEIGHT) as i32;
                    picture.text(left, line_top, line, Color::WHITE, FIELD);
                    if has_keys && place == *row {
                        // The cursor: the character behind it with the colours
                        // exchanged, or a white block at the end of the line.
                        let mut bytes = [0; 4];
                        let under = line.chars().nth(*column).unwrap_or(' ');
                        let x = left + (*column as u32 * FONT_WIDTH) as i32;
                        let under = under.encode_utf8(&mut bytes);
                        picture.text(x, line_top, under, FIELD, Color::WHITE);
                    }
                }
            }
            Kind::List { entries, chosen } => {
                picture.fill(part.area, LIST);
                for (number, entry) in entries.iter().enumerate() {
                    let line_top = top + (number as u32 * FONT_HEIGHT) as i32;
                    let behind = if *chosen == Some(number) {
                        CHOSEN
                    } else {
                        LIST
                    };
                    picture.fill(Area::new(left, line_top, width, FONT_HEIGHT), behind);
                    Self::write(picture, &mut face, (left, line_top), entry, behind);
                }
            }
        }
    }
}
