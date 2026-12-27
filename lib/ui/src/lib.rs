// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! The parts of a window (D16): labels, buttons, fields for text and lists.
//!
//! A program says once which parts its window has and where they are. After that,
//! it hands every event of the window to [`Ui::event`], which changes the parts and
//! tells what the person has done: pressed a button, ended a line in a field, or
//! chosen an entry of a list. [`Ui::draw`] then draws the parts that look different
//! now, and only those.
//!
//! One field has the keys at a time: the first one, until a click chooses another
//! one. In a field, Ctrl+C copies its text and Ctrl+V adds the text that was copied
//! last, in whichever window.

#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;

use draw::{Area, Color, FONT_HEIGHT, FONT_WIDTH, Picture};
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
}

impl Default for Ui {
    fn default() -> Ui {
        Ui::new()
    }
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
        }
    }

    fn add(&mut self, area: Area, text: &str, kind: Kind) -> Id {
        self.parts.push(Part {
            area,
            text: String::from(text),
            kind,
            marked: false,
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

    /// The entry of a list with this number, counted from 0.
    pub fn entry(&self, id: Id, number: usize) -> Option<&str> {
        match &self.parts.get(id.0)?.kind {
            Kind::List { entries, .. } => entries.get(number).map(String::as_str),
            _ => None,
        }
    }

    /// Takes a character that was typed, for the field that has the keys.
    fn typed(&mut self, character: char, window: &Window) -> Result<Option<Action>, Error> {
        let Some((focus, part)) = self
            .focus
            .and_then(|focus| Some((focus, self.parts.get_mut(focus)?)))
        else {
            return Ok(None);
        };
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
            Self::draw_part(picture, part, self.focus == Some(number));
            picture.limit_to_all();
        }
        self.empty = false;
        if shown.is_empty() {
            return Ok(());
        }
        window.show_part(shown)
    }

    fn draw_part(picture: &mut Picture, part: &Part, has_keys: bool) {
        let Area {
            left, top, width, ..
        } = part.area;
        match &part.kind {
            Kind::Label => {
                picture.fill(part.area, BACKGROUND);
                picture.text(left, top, &part.text, Color::WHITE, BACKGROUND);
            }
            Kind::Button => {
                let color = if part.marked { MARKED } else { BUTTON };
                picture.fill(part.area, color);
                // The text stands in the middle of the height, one character from
                // the left edge.
                let down = part.area.height.saturating_sub(FONT_HEIGHT) / 2;
                let text_left = left + FONT_WIDTH as i32;
                picture.text(
                    text_left,
                    top + down as i32,
                    &part.text,
                    Color::WHITE,
                    color,
                );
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
                    picture.text(left, line_top, entry, Color::WHITE, behind);
                }
            }
        }
    }
}
