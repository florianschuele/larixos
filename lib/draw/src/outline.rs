// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! A font with outlines (D16): every character is a set of closed curves, which can
//! be drawn in every size, with smooth edges.
//!
//! The font is a file in the TrueType format, which is a part of this library. A
//! file has tables. This code reads the ones that say which outline belongs to a
//! character, where the outlines are, how wide a character is and how high a line
//! is. It ignores the small programs in the file that move points for small sizes,
//! and everything about pairs of characters.
//!
//! An outline consists of straight lines and curves with one control point. To
//! draw a character, the curves become short lines. Then every row of pixels is
//! crossed by several thin horizontal lines, and for each one the parts inside the
//! outline are added up: a pixel that is half inside gets half of the colour. All
//! numbers are whole numbers, with 8 bits behind the point.
//!
//! Nothing here trusts the file: a wrong one leads to characters that are missing,
//! never to more.

use alloc::collections::BTreeMap;
use alloc::vec;
use alloc::vec::Vec;

/// Go Regular, see `third_party/README.md`.
const FILE: &[u8] = include_bytes!("../../../third_party/go-font/Go-Regular.ttf");

/// One pixel, in the numbers of this code.
const ONE: i64 = 256;
/// How many thin lines cross each row of pixels.
const LINES_IN_A_ROW: i64 = 8;
/// A curve becomes this many straight lines.
const PIECES_OF_A_CURVE: i64 = 6;
/// A character can consist of other characters, such as a letter and an accent,
/// and those of others again, but not without an end.
const MOST_LEVELS: u32 = 4;
/// What is larger is not a character.
const LARGEST_SIDE: usize = 512;

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    let bytes = data.get(at..at.checked_add(2)?)?;
    Some(u16::from_be_bytes([bytes[0], bytes[1]]))
}

fn i16_at(data: &[u8], at: usize) -> Option<i16> {
    u16_at(data, at).map(|value| value as i16)
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    let bytes = data.get(at..at.checked_add(4)?)?;
    Some(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

/// A point of an outline, in the units of the font. A point that is not on the
/// curve is the control point of a curve.
#[derive(Clone, Copy)]
struct Point {
    x: i64,
    y: i64,
    on_curve: bool,
}

/// What this code needs from the file.
struct Font {
    data: &'static [u8],
    /// Where the tables start.
    outlines: usize,
    places: usize,
    widths: usize,
    /// The part of the table of characters that this code can read.
    characters: usize,
    /// Whether the places of the outlines have 32 bits each.
    long_places: bool,
    outline_count: u16,
    width_count: u16,
    /// How far a line reaches above and below the line that the letters stand on.
    ascent: i64,
    descent: i64,
}

impl Font {
    fn table(data: &[u8], name: &[u8; 4]) -> Option<usize> {
        let count = usize::from(u16_at(data, 4)?);
        (0..count)
            .map(|number| 12 + 16 * number)
            .find(|&entry| data.get(entry..entry + 4) == Some(name))
            .and_then(|entry| u32_at(data, entry + 8))
            .map(|start| start as usize)
    }

    fn read(data: &'static [u8]) -> Option<Font> {
        let head = Font::table(data, b"head")?;
        let line = Font::table(data, b"hhea")?;
        let most = Font::table(data, b"maxp")?;
        let map = Font::table(data, b"cmap")?;
        // The table of characters has several parts. This code reads the kind
        // with the number 4, for the characters of Unicode up to 65535.
        let parts = usize::from(u16_at(data, map + 2)?);
        let characters = (0..parts)
            .filter_map(|number| {
                let entry = map + 4 + 8 * number;
                let platform = u16_at(data, entry)?;
                let start = map + u32_at(data, entry + 4)? as usize;
                (matches!(platform, 0 | 3) && u16_at(data, start)? == 4).then_some(start)
            })
            .next()?;
        let ascent = i64::from(i16_at(data, line + 4)?);
        let descent = -i64::from(i16_at(data, line + 6)?);
        if ascent + descent <= 0 {
            return None;
        }
        Some(Font {
            data,
            outlines: Font::table(data, b"glyf")?,
            places: Font::table(data, b"loca")?,
            widths: Font::table(data, b"hmtx")?,
            characters,
            long_places: i16_at(data, head + 50)? != 0,
            outline_count: u16_at(data, most + 4)?,
            width_count: u16_at(data, line + 34)?,
            ascent,
            descent,
        })
    }

    /// The number of the outline of a character. 0 is the outline for characters
    /// that the font does not have.
    fn outline_of(&self, character: char) -> u16 {
        let find = || {
            let code = u16::try_from(u32::from(character)).ok()?;
            let table = self.characters;
            let doubled = usize::from(u16_at(self.data, table + 6)?);
            // Four lists of the same length: the last and the first character of
            // each range, what to add, and where a list for the range is.
            let (ends, starts) = (table + 14, table + 16 + doubled);
            let (adds, lists) = (starts + doubled, starts + 2 * doubled);
            for range in (0..doubled).step_by(2) {
                let end = u16_at(self.data, ends + range)?;
                if end < code {
                    continue;
                }
                let start = u16_at(self.data, starts + range)?;
                if start > code {
                    return None;
                }
                let add = u16_at(self.data, adds + range)?;
                let list = u16_at(self.data, lists + range)?;
                if list == 0 {
                    return Some(code.wrapping_add(add));
                }
                let entry = lists + range + usize::from(list) + 2 * usize::from(code - start);
                let found = u16_at(self.data, entry)?;
                return (found != 0).then(|| found.wrapping_add(add));
            }
            None
        };
        find()
            .filter(|outline| *outline < self.outline_count)
            .unwrap_or(0)
    }

    /// How far the next character is from this one, in the units of the font.
    fn width_of(&self, outline: u16) -> i64 {
        // The last entry of the table counts for all outlines behind it.
        let entry = outline.min(self.width_count.saturating_sub(1));
        let width = u16_at(self.data, self.widths + 4 * usize::from(entry));
        i64::from(width.unwrap_or(0))
    }

    /// Where the description of an outline starts and ends in the file.
    fn place_of(&self, outline: u16) -> Option<(usize, usize)> {
        let outline = usize::from(outline);
        let place = |number: usize| {
            Some(if self.long_places {
                u32_at(self.data, self.places + 4 * number)? as usize
            } else {
                2 * usize::from(u16_at(self.data, self.places + 2 * number)?)
            })
        };
        let (start, end) = (place(outline)?, place(outline + 1)?);
        (start < end).then_some((self.outlines + start, self.outlines + end))
    }

    /// Adds the closed curves of an outline to a list, moved by a distance.
    fn curves(&self, outline: u16, moved: (i64, i64), level: u32, curves: &mut Vec<Vec<Point>>) {
        // An outline that is wrong in the file is left out.
        let _ = self.read_curves(outline, moved, level, curves);
    }

    fn read_curves(
        &self,
        outline: u16,
        moved: (i64, i64),
        level: u32,
        curves: &mut Vec<Vec<Point>>,
    ) -> Option<()> {
        let (start, end) = self.place_of(outline)?;
        let data = self.data.get(..end)?;
        let count = i16_at(data, start)?;
        if count < 0 {
            return self.read_parts(data, start + 10, moved, level, curves);
        }
        let count = usize::from(count as u16);
        let ends = start + 10;
        let point_count = match count {
            0 => 0,
            _ => usize::from(u16_at(data, ends + 2 * (count - 1))?) + 1,
        };
        // Behind the ends of the curves come small programs, which are skipped.
        let mut at = ends + 2 * count;
        at += 2 + usize::from(u16_at(data, at)?);
        // One byte for each point says how its numbers are stored. A byte can
        // count for several points.
        let mut kinds = Vec::with_capacity(point_count);
        while kinds.len() < point_count {
            let kind = *data.get(at)?;
            at += 1;
            let mut times = 1;
            if kind & 8 != 0 {
                times += usize::from(*data.get(at)?);
                at += 1;
            }
            kinds.extend(core::iter::repeat_n(
                kind,
                times.min(point_count - kinds.len()),
            ));
        }
        // First all distances to the right, then all distances up, each from the
        // point before.
        let mut read = |short: u8, same: u8| -> Option<Vec<i64>> {
            let mut value = 0;
            let mut values = Vec::with_capacity(point_count);
            for kind in &kinds {
                if kind & short != 0 {
                    let step = i64::from(*data.get(at)?);
                    at += 1;
                    value += if kind & same != 0 { step } else { -step };
                } else if kind & same == 0 {
                    value += i64::from(i16_at(data, at)?);
                    at += 2;
                }
                values.push(value);
            }
            Some(values)
        };
        let xs = read(2, 16)?;
        let ys = read(4, 32)?;
        let mut first = 0;
        for curve in 0..count {
            let last = usize::from(u16_at(data, ends + 2 * curve)?);
            if last < first || last >= point_count {
                return None;
            }
            let points = (first..=last).map(|point| Point {
                x: xs[point] + moved.0,
                y: ys[point] + moved.1,
                on_curve: kinds[point] & 1 != 0,
            });
            curves.push(points.collect());
            first = last + 1;
        }
        Some(())
    }

    /// Reads an outline that consists of other outlines.
    fn read_parts(
        &self,
        data: &[u8],
        mut at: usize,
        moved: (i64, i64),
        level: u32,
        curves: &mut Vec<Vec<Point>>,
    ) -> Option<()> {
        const WORDS: u16 = 1;
        const DISTANCES: u16 = 2;
        const ONE_SCALE: u16 = 8;
        const MORE: u16 = 0x20;
        const TWO_SCALES: u16 = 0x40;
        const FOUR_SCALES: u16 = 0x80;
        if level == MOST_LEVELS {
            return None;
        }
        loop {
            let kind = u16_at(data, at)?;
            let part = u16_at(data, at + 2)?;
            at += 4;
            let (right, up) = if kind & WORDS != 0 {
                at += 4;
                (
                    i64::from(i16_at(data, at - 4)?),
                    i64::from(i16_at(data, at - 2)?),
                )
            } else {
                at += 2;
                (
                    i64::from(*data.get(at - 2)? as i8),
                    i64::from(*data.get(at - 1)? as i8),
                )
            };
            // A part can also be placed by two points that meet, which fonts for
            // our letters do not use. Such a part stays where it is.
            let distance = if kind & DISTANCES != 0 {
                (right, up)
            } else {
                (0, 0)
            };
            // A part can be made larger or smaller, which is ignored.
            at += match kind {
                kind if kind & ONE_SCALE != 0 => 2,
                kind if kind & TWO_SCALES != 0 => 4,
                kind if kind & FOUR_SCALES != 0 => 8,
                _ => 0,
            };
            let moved = (moved.0 + distance.0, moved.1 + distance.1);
            self.curves(part, moved, level + 1, curves);
            if kind & MORE == 0 {
                return Some(());
            }
        }
    }
}

/// A straight line of an outline, in pixels with 8 bits behind the point, from the
/// upper left corner of the line of text.
#[derive(Clone, Copy)]
struct Line {
    from: (i64, i64),
    to: (i64, i64),
}

/// A character as pixels: how much of each pixel is inside its outline.
struct Shape {
    /// Where its pixels start, from the left edge of the character and from the
    /// upper edge of the line.
    left: i32,
    top: i32,
    width: usize,
    height: usize,
    /// For each pixel, row by row: 0 for outside, 255 for inside.
    inside: Vec<u8>,
    /// How far the next character is.
    advance: u32,
}

/// The font in one size. It keeps the characters that it has drawn, so that each
/// one is worked out only once.
pub struct Typeface {
    font: Font,
    height: u32,
    shapes: BTreeMap<char, Shape>,
}

impl Typeface {
    /// The font with lines of this height in pixels. Returns `None` if the font
    /// file of this library is wrong.
    pub fn new(height: u32) -> Option<Typeface> {
        Some(Typeface {
            font: Font::read(FILE)?,
            height,
            shapes: BTreeMap::new(),
        })
    }

    /// The height of a line in pixels.
    pub fn height(&self) -> u32 {
        self.height
    }

    /// Turns a distance in the units of the font into pixels with 8 bits behind
    /// the point. A line of text is as high as the font says from its highest to
    /// its lowest place.
    fn scaled(&self, units: i64) -> i64 {
        units * i64::from(self.height) * ONE / (self.font.ascent + self.font.descent)
    }

    /// Turns the closed curves of a character into straight lines.
    fn lines(&self, curves: &[Vec<Point>]) -> Vec<Line> {
        let mut lines = Vec::new();
        // Up in the font is a smaller number on the screen.
        let place = |point: (i64, i64)| {
            (
                self.scaled(point.0),
                self.scaled(self.font.ascent - point.1),
            )
        };
        let middle = |a: Point, b: Point| ((a.x + b.x) / 2, (a.y + b.y) / 2);
        for curve in curves {
            let count = curve.len();
            let Some(start) = curve.iter().position(|point| point.on_curve) else {
                continue;
            };
            let mut from = (curve[start].x, curve[start].y);
            let mut control: Option<Point> = None;
            // Once around, back to the first point.
            for step in 1..=count {
                let point = curve[(start + step) % count];
                // Between two control points lies a point of the curve that the
                // file leaves out.
                let to = match (control, point.on_curve) {
                    (None, false) => {
                        control = Some(point);
                        continue;
                    }
                    (Some(before), false) => middle(before, point),
                    (_, true) => (point.x, point.y),
                };
                match control {
                    None => lines.push(Line {
                        from: place(from),
                        to: place(to),
                    }),
                    Some(bend) => {
                        let (start, bend, end) = (place(from), place((bend.x, bend.y)), place(to));
                        let mut last = start;
                        let all = PIECES_OF_A_CURVE;
                        for piece in 1..=all {
                            let rest = all - piece;
                            let at = |a: i64, b: i64, c: i64| {
                                (rest * rest * a + 2 * rest * piece * b + piece * piece * c)
                                    / (all * all)
                            };
                            let next = (at(start.0, bend.0, end.0), at(start.1, bend.1, end.1));
                            lines.push(Line {
                                from: last,
                                to: next,
                            });
                            last = next;
                        }
                    }
                }
                control = if point.on_curve { None } else { Some(point) };
                from = to;
            }
        }
        lines
    }

    /// Works out the pixels of a character.
    fn shape(&self, character: char) -> Shape {
        let outline = self.font.outline_of(character);
        let advance = ((self.scaled(self.font.width_of(outline)) + ONE / 2) / ONE).max(0) as u32;
        let mut curves = Vec::new();
        self.font.curves(outline, (0, 0), 0, &mut curves);
        let lines = self.lines(&curves);
        let ends = || lines.iter().flat_map(|line| [line.from, line.to]);
        let low = |value: Option<i64>| value.unwrap_or(0).div_euclid(ONE);
        let high = |value: Option<i64>| (value.unwrap_or(0) + ONE - 1).div_euclid(ONE);
        let (left, right) = (
            low(ends().map(|p| p.0).min()),
            high(ends().map(|p| p.0).max()),
        );
        let (top, bottom) = (
            low(ends().map(|p| p.1).min()),
            high(ends().map(|p| p.1).max()),
        );
        let width = usize::try_from(right - left).unwrap_or(0).min(LARGEST_SIDE);
        let height = usize::try_from(bottom - top).unwrap_or(0).min(LARGEST_SIDE);
        let mut inside = vec![0; width * height];
        let mut crossings: Vec<(i64, i64)> = Vec::new();
        let mut row_sums = vec![0_i64; width];
        for row in 0..height {
            row_sums.fill(0);
            for thin in 0..LINES_IN_A_ROW {
                let y = (top + row as i64) * ONE + (2 * thin + 1) * ONE / (2 * LINES_IN_A_ROW);
                // Where the thin line crosses the outline, and in which direction
                // the outline runs there.
                crossings.clear();
                for line in &lines {
                    let ((x0, y0), (x1, y1)) = (line.from, line.to);
                    let direction = match () {
                        () if y0 <= y && y < y1 => 1,
                        () if y1 <= y && y < y0 => -1,
                        () => continue,
                    };
                    let x = x0 + (x1 - x0) * (y - y0) / (y1 - y0);
                    crossings.push((x - left * ONE, direction));
                }
                crossings.sort_unstable();
                // A place is inside as long as the directions do not add up to 0.
                let mut turns = 0;
                let mut entered = 0;
                for &(x, direction) in &crossings {
                    if turns == 0 {
                        entered = x;
                    }
                    turns += direction;
                    if turns == 0 {
                        let (from, to) = (entered.max(0), x.min(width as i64 * ONE));
                        let mut pixel = from / ONE;
                        while pixel * ONE < to {
                            let part = to.min((pixel + 1) * ONE) - from.max(pixel * ONE);
                            row_sums[pixel as usize] += part;
                            pixel += 1;
                        }
                    }
                }
            }
            for (pixel, sum) in row_sums.iter().enumerate() {
                let share = sum * 255 / (ONE * LINES_IN_A_ROW);
                inside[row * width + pixel] = share.clamp(0, 255) as u8;
            }
        }
        Shape {
            left: left as i32,
            top: top as i32,
            width,
            height,
            inside,
            advance,
        }
    }

    fn shape_of(&mut self, character: char) -> &Shape {
        if !self.shapes.contains_key(&character) {
            let shape = self.shape(character);
            self.shapes.insert(character, shape);
        }
        &self.shapes[&character]
    }

    /// How wide a text is in pixels.
    pub fn width(&mut self, text: &str) -> u32 {
        text.chars()
            .map(|character| self.shape_of(character).advance)
            .sum()
    }

    /// Calls a function for every pixel of a text that is not empty, with its
    /// place from the upper left corner of the text and with how much of it the
    /// text covers, up to 255. Returns the width of the text.
    pub fn pixels(&mut self, text: &str, mut pixel: impl FnMut(i32, i32, u8)) -> u32 {
        let mut pen = 0;
        for character in text.chars() {
            let shape = self.shape_of(character);
            for row in 0..shape.height {
                for column in 0..shape.width {
                    let share = shape.inside[row * shape.width + column];
                    if share != 0 {
                        let x = pen as i32 + shape.left + column as i32;
                        pixel(x, shape.top + row as i32, share);
                    }
                }
            }
            pen += shape.advance;
        }
        pen
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::string::String;

    /// A character as text: a row of the picture is a line, and a pixel that is
    /// more than half inside is a "#".
    fn picture(face: &mut Typeface, character: char) -> Vec<String> {
        let height = face.height() as usize;
        let mut text = [0; 4];
        let text = character.encode_utf8(&mut text);
        let width = face.width(text) as usize;
        let mut rows = vec![vec![b'.'; width]; height];
        face.pixels(text, |x, y, share| {
            let (x, y) = (x as usize, y as usize);
            if y < height && x < width && share > 127 {
                rows[y][x] = b'#';
            }
        });
        rows.into_iter()
            .map(|row| String::from_utf8(row).unwrap())
            .collect()
    }

    #[test]
    fn reads_the_font() {
        let font = Font::read(FILE).unwrap();
        assert_ne!(font.outline_of('A'), 0);
        assert_ne!(font.outline_of('A'), font.outline_of('B'));
        // A character that the font does not have.
        assert_eq!(font.outline_of('\u{4e00}'), 0);
    }

    #[test]
    fn letters_have_different_widths() {
        let mut face = Typeface::new(32).unwrap();
        assert!(face.width("i") < face.width("m"));
        assert_eq!(face.width("im"), face.width("i") + face.width("m"));
        // A space is empty, and has a width.
        assert!(face.width(" ") > 0);
        let mut pixels = 0;
        face.pixels(" ", |_, _, _| pixels += 1);
        assert_eq!(pixels, 0);
    }

    #[test]
    fn draws_a_capital_l() {
        let mut face = Typeface::new(32).unwrap();
        let rows = picture(&mut face, 'L');
        let filled = |row: &String| row.bytes().filter(|&byte| byte == b'#').count();
        // The stem: a few pixels wide, in the same columns over many rows.
        let stem: Vec<&String> = rows
            .iter()
            .filter(|row| (2..=5).contains(&filled(row)))
            .collect();
        assert!(stem.len() >= 15, "{rows:#?}");
        assert!(stem.windows(2).all(|pair| pair[0] == pair[1]), "{rows:#?}");
        // The foot: at least three times as wide as the stem, below it.
        let foot = rows
            .iter()
            .rposition(|row| filled(row) >= 3 * filled(stem[0]))
            .unwrap();
        let last_stem = rows.iter().rposition(|row| row == stem[0]).unwrap();
        assert!(foot > last_stem, "{rows:#?}");
        // Nothing above the letter and nothing below the line it stands on.
        assert_eq!(filled(&rows[0]), 0, "{rows:#?}");
        assert_eq!(filled(&rows[31]), 0, "{rows:#?}");
    }

    #[test]
    fn a_ring_is_empty_inside() {
        let mut face = Typeface::new(48).unwrap();
        let rows = picture(&mut face, 'O');
        // A row through the middle of the letter: filled, empty, filled.
        let middle = rows.iter().filter(|row| row.contains('#')).nth(12).unwrap();
        let parts: Vec<&str> = middle.split('.').filter(|part| !part.is_empty()).collect();
        assert_eq!(parts.len(), 2, "{rows:#?}");
    }

    #[test]
    fn a_letter_with_an_accent_has_both() {
        let mut face = Typeface::new(48).unwrap();
        let count = |rows: Vec<String>| rows.concat().bytes().filter(|&b| b == b'#').count();
        let plain = count(picture(&mut face, 'a'));
        let accent = count(picture(&mut face, '\u{e4}'));
        assert!(accent > plain, "{accent} {plain}");
    }
}
