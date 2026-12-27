// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Drawing into memory that holds a picture: the screen, a window, or a picture that
//! a program keeps for itself (D16). The memory has 32 bits for each pixel, line by
//! line.
//!
//! This library knows areas of one colour, text in one fixed font, text in a font
//! with outlines in every size, and copying a part of one picture into another. Everything outside of the picture is left out,
//! so no caller has to check its numbers.

#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

use alloc::vec;
use alloc::vec::Vec;

use larix::{Error, Mapping, Memory, ScreenLayout};

mod font {
    include!(concat!(env!("OUT_DIR"), "/font.rs"));
}
mod outline;

pub use outline::Typeface;

/// The size of every character of the font, in pixels.
pub const FONT_WIDTH: u32 = 8;
/// See [`FONT_WIDTH`].
pub const FONT_HEIGHT: u32 = 16;

const FIRST_CHARACTER: u8 = 32;

/// A colour, with a value from 0 to 255 for each of its three parts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color {
    /// How much red.
    pub red: u8,
    /// How much green.
    pub green: u8,
    /// How much blue.
    pub blue: u8,
}

impl Color {
    /// No light at all.
    pub const BLACK: Color = Color::new(0, 0, 0);
    /// All light.
    pub const WHITE: Color = Color::new(255, 255, 255);

    /// A colour from its three parts.
    pub const fn new(red: u8, green: u8, blue: u8) -> Color {
        Color { red, green, blue }
    }
}

/// A part of a picture: its upper left corner, and its size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    /// Pixels from the left edge.
    pub left: i32,
    /// Pixels from the upper edge.
    pub top: i32,
    /// How many pixels wide.
    pub width: u32,
    /// How many pixels high.
    pub height: u32,
}

impl Area {
    /// An area from its corner and its size.
    pub const fn new(left: i32, top: i32, width: u32, height: u32) -> Area {
        Area {
            left,
            top,
            width,
            height,
        }
    }

    fn right(&self) -> i64 {
        i64::from(self.left) + i64::from(self.width)
    }

    fn bottom(&self) -> i64 {
        i64::from(self.top) + i64::from(self.height)
    }

    /// Whether a place is inside.
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.left
            && y >= self.top
            && i64::from(x) < self.right()
            && i64::from(y) < self.bottom()
    }

    /// The part that both areas have in common. It can be empty.
    pub fn common(&self, other: &Area) -> Area {
        let left = self.left.max(other.left);
        let top = self.top.max(other.top);
        let right = self.right().min(other.right());
        let bottom = self.bottom().min(other.bottom());
        Area {
            left,
            top,
            width: (right - i64::from(left)).max(0) as u32,
            height: (bottom - i64::from(top)).max(0) as u32,
        }
    }

    /// The smallest area that contains both. An empty one counts for nothing.
    pub fn around(&self, other: &Area) -> Area {
        if self.is_empty() {
            return *other;
        }
        if other.is_empty() {
            return *self;
        }
        let left = self.left.min(other.left);
        let top = self.top.min(other.top);
        let right = self.right().max(other.right());
        let bottom = self.bottom().max(other.bottom());
        Area {
            left,
            top,
            width: (right - i64::from(left)) as u32,
            height: (bottom - i64::from(top)) as u32,
        }
    }

    /// Whether it contains no pixel.
    pub fn is_empty(&self) -> bool {
        self.width == 0 || self.height == 0
    }
}

/// Where the pixels of a picture are.
#[derive(Debug)]
enum Pixels {
    /// In memory that other programs or a device see too.
    Shared(Mapping),
    /// In memory of this program alone.
    Own(Vec<u32>),
}

/// Memory with a picture in it, to draw into.
#[derive(Debug)]
pub struct Picture {
    pixels: Pixels,
    layout: ScreenLayout,
    /// Only this part changes when something is drawn.
    limit: Area,
}

/// How a picture is laid out that a program creates for itself, and how every window
/// is laid out: no gaps between the lines, and red, green and blue from the highest
/// byte in use to the lowest.
pub const fn plain_layout(width: u32, height: u32) -> ScreenLayout {
    ScreenLayout {
        width,
        height,
        stride: width,
        red_shift: 16,
        green_shift: 8,
        blue_shift: 0,
    }
}

impl Picture {
    /// Makes memory with a picture usable for drawing: the screen, or a window.
    pub fn new(memory: &Memory, layout: ScreenLayout) -> Result<Picture, Error> {
        Ok(Picture {
            pixels: Pixels::Shared(memory.map_writable(layout.size())?),
            layout,
            limit: Area::new(0, 0, layout.width, layout.height),
        })
    }

    /// A black picture in memory of this program.
    pub fn own(width: u32, height: u32) -> Picture {
        Picture {
            pixels: Pixels::Own(vec![0; width as usize * height as usize]),
            layout: plain_layout(width, height),
            limit: Area::new(0, 0, width, height),
        }
    }

    /// How many pixels a line has.
    pub fn width(&self) -> u32 {
        self.layout.width
    }

    /// How many lines there are.
    pub fn height(&self) -> u32 {
        self.layout.height
    }

    /// The whole picture as an area.
    pub fn area(&self) -> Area {
        Area::new(0, 0, self.layout.width, self.layout.height)
    }

    /// From now on, drawing changes only this part of the picture.
    pub fn limit_to(&mut self, area: Area) {
        self.limit = self.area().common(&area);
    }

    /// Drawing changes the whole picture again.
    pub fn limit_to_all(&mut self) {
        self.limit = self.area();
    }

    fn get(&self, place: usize) -> u32 {
        match &self.pixels {
            Pixels::Shared(mapping) => mapping.read(place),
            Pixels::Own(pixels) => pixels[place],
        }
    }

    fn set(&mut self, place: usize, value: u32) {
        match &mut self.pixels {
            Pixels::Shared(mapping) => mapping.write(place, value),
            Pixels::Own(pixels) => pixels[place] = value,
        }
    }

    fn place(&self, x: i32, y: i32) -> usize {
        y as usize * self.layout.stride as usize + x as usize
    }

    /// The number that stands for a colour in the memory.
    fn value(&self, color: Color) -> u32 {
        u32::from(color.red) << self.layout.red_shift
            | u32::from(color.green) << self.layout.green_shift
            | u32::from(color.blue) << self.layout.blue_shift
    }

    /// The colour that a number of another picture stands for, as a number of this
    /// one.
    fn convert(&self, value: u32, from: &ScreenLayout) -> u32 {
        let part = |shift: u8| value >> shift & 0xff;
        part(from.red_shift) << self.layout.red_shift
            | part(from.green_shift) << self.layout.green_shift
            | part(from.blue_shift) << self.layout.blue_shift
    }

    /// Gives an area one colour.
    pub fn fill(&mut self, area: Area, color: Color) {
        let value = self.value(color);
        let area = self.limit.common(&area);
        for y in area.top..area.top + area.height as i32 {
            let line = self.place(area.left, y);
            for x in 0..area.width as usize {
                self.set(line + x, value);
            }
        }
    }

    /// Draws a character with its upper left corner at a place, on a background. A
    /// character that the font does not have becomes a question mark.
    pub fn character(&mut self, left: i32, top: i32, character: u8, color: Color, behind: Color) {
        let known =
            (FIRST_CHARACTER..FIRST_CHARACTER + font::GLYPHS.len() as u8).contains(&character);
        let glyph =
            &font::GLYPHS[usize::from(if known { character } else { b'?' } - FIRST_CHARACTER)];
        let (color, behind) = (self.value(color), self.value(behind));
        for (row, bits) in (0..FONT_HEIGHT as i32).zip(glyph) {
            for column in 0..FONT_WIDTH as i32 {
                let (x, y) = (left + column, top + row);
                if self.limit.contains(x, y) {
                    let set = bits & (0x80 >> column) != 0;
                    self.set(self.place(x, y), if set { color } else { behind });
                }
            }
        }
    }

    /// Draws a text in one line, from a place on.
    pub fn text(&mut self, left: i32, top: i32, text: &str, color: Color, behind: Color) {
        for (number, character) in text.bytes().enumerate() {
            let x = left + (number as u32 * FONT_WIDTH) as i32;
            self.character(x, top, character, color, behind);
        }
    }

    /// Draws a text in a font with outlines, with its upper left corner at a place,
    /// on a background. The edges of the characters are smooth: a pixel that a
    /// character covers in part gets a colour between the two. Returns the width
    /// of the text in pixels.
    pub fn smooth_text(
        &mut self,
        face: &mut Typeface,
        left: i32,
        top: i32,
        text: &str,
        color: Color,
        behind: Color,
    ) -> u32 {
        let width = face.width(text);
        self.fill(Area::new(left, top, width, face.height()), behind);
        let between = |text: u8, behind: u8, share: u8| {
            let (text, behind, share) = (u32::from(text), u32::from(behind), u32::from(share));
            ((text * share + behind * (255 - share)) / 255) as u8
        };
        face.pixels(text, |x, y, share| {
            let (x, y) = (left + x, top + y);
            if self.limit.contains(x, y) {
                let mixed = Color::new(
                    between(color.red, behind.red, share),
                    between(color.green, behind.green, share),
                    between(color.blue, behind.blue, share),
                );
                self.set(self.place(x, y), self.value(mixed));
            }
        })
    }

    /// Copies a part of another picture to a place in this one. `from` is the part of
    /// the other picture, and its corner lands at `left` and `top`.
    pub fn draw(&mut self, left: i32, top: i32, other: &Picture, from: Area) {
        // The part that exists in the other picture, moved to its place here, and
        // of that the part that may change.
        let from = other.area().common(&from);
        let moved = Area::new(left, top, from.width, from.height);
        let target = self.limit.common(&moved);
        let same = self.layout.red_shift == other.layout.red_shift
            && self.layout.green_shift == other.layout.green_shift
            && self.layout.blue_shift == other.layout.blue_shift;
        for row in 0..target.height as i32 {
            let y = target.top + row;
            let from_line = other.place(from.left + target.left - left, from.top + y - top);
            let line = self.place(target.left, y);
            for x in 0..target.width as usize {
                let value = other.get(from_line + x);
                let value = if same {
                    value
                } else {
                    self.convert(value, &other.layout)
                };
                self.set(line + x, value);
            }
        }
    }

    /// Copies the pixels of an area into a buffer, line by line, as the numbers that
    /// stand for them in the memory. Places outside of the picture give 0.
    pub fn copy_out(&self, left: u32, top: u32, width: u32, pixels: &mut [u32]) {
        for (index, pixel) in pixels.iter_mut().enumerate() {
            let (x, y) = (left + index as u32 % width, top + index as u32 / width);
            let inside = x < self.layout.width && y < self.layout.height;
            *pixel = if inside {
                self.get(self.place(x as i32, y as i32))
            } else {
                0
            };
        }
    }

    /// Puts pixels back that [`copy_out`](Picture::copy_out) has copied.
    pub fn copy_in(&mut self, left: u32, top: u32, width: u32, pixels: &[u32]) {
        for (index, pixel) in pixels.iter().enumerate() {
            let (x, y) = (left + index as u32 % width, top + index as u32 / width);
            if x < self.layout.width && y < self.layout.height {
                self.set(self.place(x as i32, y as i32), *pixel);
            }
        }
    }
}
