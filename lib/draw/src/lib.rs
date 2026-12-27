// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Drawing into memory that holds a picture: the screen, or later a window (D16).
//! The memory has 32 bits for each pixel, line by line.
//!
//! This library knows areas of one colour and text in one fixed font. Everything
//! outside of the picture is left out, so no caller has to check its numbers.

#![no_std]
#![forbid(unsafe_code)]

use larix::{Error, Mapping, Memory, ScreenLayout};

mod font {
    include!(concat!(env!("OUT_DIR"), "/font.rs"));
}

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

/// Memory with a picture in it, to draw into.
#[derive(Debug)]
pub struct Picture {
    pixels: Mapping,
    layout: ScreenLayout,
}

impl Picture {
    /// Makes the memory of a picture usable for drawing.
    pub fn new(memory: &Memory, layout: ScreenLayout) -> Result<Picture, Error> {
        Ok(Picture {
            pixels: memory.map_writable(layout.size())?,
            layout,
        })
    }

    /// How many pixels a line has.
    pub fn width(&self) -> u32 {
        self.layout.width
    }

    /// How many lines there are.
    pub fn height(&self) -> u32 {
        self.layout.height
    }

    /// The number that stands for a colour in the memory.
    fn value(&self, color: Color) -> u32 {
        u32::from(color.red) << self.layout.red_shift
            | u32::from(color.green) << self.layout.green_shift
            | u32::from(color.blue) << self.layout.blue_shift
    }

    /// Gives an area one colour.
    pub fn fill(&mut self, left: u32, top: u32, width: u32, height: u32, color: Color) {
        let value = self.value(color);
        let right = left.saturating_add(width).min(self.layout.width);
        let bottom = top.saturating_add(height).min(self.layout.height);
        for y in top..bottom {
            let line = y as usize * self.layout.stride as usize;
            for x in left..right {
                self.pixels.write(line + x as usize, value);
            }
        }
    }

    /// Copies the pixels of an area into a buffer, line by line, as the numbers that
    /// stand for them in the memory. Places outside of the picture give 0.
    pub fn copy_out(&self, left: u32, top: u32, width: u32, pixels: &mut [u32]) {
        for (index, pixel) in pixels.iter_mut().enumerate() {
            let (x, y) = (left + index as u32 % width, top + index as u32 / width);
            let inside = x < self.layout.width && y < self.layout.height;
            let place = y as usize * self.layout.stride as usize + x as usize;
            *pixel = if inside { self.pixels.read(place) } else { 0 };
        }
    }

    /// Puts pixels back that [`copy_out`](Picture::copy_out) has copied.
    pub fn copy_in(&mut self, left: u32, top: u32, width: u32, pixels: &[u32]) {
        for (index, pixel) in pixels.iter().enumerate() {
            let (x, y) = (left + index as u32 % width, top + index as u32 / width);
            if x < self.layout.width && y < self.layout.height {
                let place = y as usize * self.layout.stride as usize + x as usize;
                self.pixels.write(place, *pixel);
            }
        }
    }

    /// Draws a character with its upper left corner at a place, on a background. A
    /// character that the font does not have becomes a question mark.
    pub fn character(&mut self, left: u32, top: u32, character: u8, color: Color, behind: Color) {
        let known =
            (FIRST_CHARACTER..FIRST_CHARACTER + font::GLYPHS.len() as u8).contains(&character);
        let glyph =
            &font::GLYPHS[usize::from(if known { character } else { b'?' } - FIRST_CHARACTER)];
        let (color, behind) = (self.value(color), self.value(behind));
        for (row, bits) in (0..FONT_HEIGHT).zip(glyph) {
            let y = top + row;
            if y >= self.layout.height {
                break;
            }
            let line = y as usize * self.layout.stride as usize;
            for column in 0..FONT_WIDTH {
                let x = left + column;
                if x < self.layout.width {
                    let set = bits & (0x80 >> column) != 0;
                    self.pixels
                        .write(line + x as usize, if set { color } else { behind });
                }
            }
        }
    }
}
