// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! The work of the printf family. The C file `variadic.c` takes the arguments of a
//! call apart, and this code reads the format and writes the text.
//!
//! Supported are the conversions d, i, u, x, X, o, c, s, p and %, the flags "-", "0",
//! "+", " " and "#", a width and a precision, also as a star, and the lengths h, l,
//! ll, z, j and t. There are no numbers with a fraction.

use core::ffi::{CStr, c_char, c_int};

use crate::errno::{EBADF, fail, number};
use crate::state;

/// Where the text goes: to an open file, or into a buffer of a C program.
struct Target<'a> {
    file: c_int,
    buffer: Option<&'a mut [u8]>,
    /// The bytes that are collected for the file and not written yet.
    piece: [u8; 128],
    piece_length: usize,
    /// How many bytes the whole text has, whether they had room or not.
    length: usize,
    failed: bool,
}

impl Target<'_> {
    fn flush(&mut self) {
        let bytes = &self.piece[..self.piece_length];
        let written = state::with(|state| {
            let place = usize::try_from(self.file).ok()?;
            Some(state.files.get_mut(place)?.as_mut()?.write(bytes))
        });
        match written {
            Some(Ok(())) => {}
            Some(Err(error)) => {
                fail(number(error));
                self.failed = true;
            }
            None => {
                fail(EBADF);
                self.failed = true;
            }
        }
        self.piece_length = 0;
    }

    fn put(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            match &mut self.buffer {
                // The last place of a buffer is for the zero byte.
                Some(buffer) => {
                    if self.length + 1 < buffer.len() {
                        buffer[self.length] = byte;
                    }
                }
                None => {
                    if self.piece_length == self.piece.len() {
                        self.flush();
                    }
                    self.piece[self.piece_length] = byte;
                    self.piece_length += 1;
                }
            }
            self.length += 1;
        }
    }

    fn fill(&mut self, byte: u8, count: usize) {
        for _ in 0..count {
            self.put(&[byte]);
        }
    }

    fn finish(mut self) -> c_int {
        match &mut self.buffer {
            Some(buffer) => {
                if let Some(end) = buffer.len().checked_sub(1) {
                    buffer[self.length.min(end)] = 0;
                }
            }
            None => self.flush(),
        }
        if self.failed {
            return -1;
        }
        c_int::try_from(self.length).unwrap_or(c_int::MAX)
    }
}

/// How one value is to be written.
#[derive(Default)]
struct Place {
    left: bool,
    zeros: bool,
    plus: bool,
    space: bool,
    prefix: bool,
    width: usize,
    precision: Option<usize>,
}

/// Writes a text with its padding. The sign and the prefix of a number come before
/// the zeros that fill its width.
fn put_padded(target: &mut Target, place: &Place, before: &[u8], zeros: usize, text: &[u8]) {
    let length = before.len() + zeros + text.len();
    let padding = place.width.saturating_sub(length);
    let with_zeros = place.zeros && !place.left && place.precision.is_none();
    if !place.left && !with_zeros {
        target.fill(b' ', padding);
    }
    target.put(before);
    if with_zeros {
        target.fill(b'0', padding);
    }
    target.fill(b'0', zeros);
    target.put(text);
    if place.left {
        target.fill(b' ', padding);
    }
}

fn put_number(
    target: &mut Target,
    place: &Place,
    before: &[u8],
    mut value: u64,
    base: u64,
    capitals: bool,
) {
    let digits: &[u8; 16] = if capitals {
        b"0123456789ABCDEF"
    } else {
        b"0123456789abcdef"
    };
    let mut text = [0; 24];
    let mut start = text.len();
    while value != 0 || start == text.len() {
        start -= 1;
        text[start] = digits[(value % base) as usize];
        value /= base;
    }
    let text = &text[start..];
    let zeros = place.precision.unwrap_or(0).saturating_sub(text.len());
    put_padded(target, place, before, zeros, text);
}

/// Reads a number in the format, or takes it from the values if there is a star.
fn take_number(format: &mut &[u8], values: &mut impl Iterator<Item = u64>) -> Option<i64> {
    if let Some((b'*', rest)) = format.split_first() {
        *format = rest;
        return Some(values.next().unwrap_or(0) as i64);
    }
    let mut number = None;
    while let Some((digit @ b'0'..=b'9', rest)) = format.split_first() {
        number = Some(number.unwrap_or(0_i64).saturating_mul(10) + i64::from(digit - b'0'));
        *format = rest;
    }
    number
}

/// Writes what one "%" in the format asks for. The format starts behind the "%".
///
/// # Safety
///
/// The values are those that the caller of printf has given for this format. A value
/// for "%s" is null or leads to a text that ends with a zero byte.
unsafe fn put_place(
    target: &mut Target,
    format: &mut &[u8],
    values: &mut impl Iterator<Item = u64>,
) {
    let mut place = Place::default();
    while let Some((&flag, rest)) = format.split_first() {
        match flag {
            b'-' => place.left = true,
            b'0' => place.zeros = true,
            b'+' => place.plus = true,
            b' ' => place.space = true,
            b'#' => place.prefix = true,
            _ => break,
        }
        *format = rest;
    }
    if let Some(width) = take_number(format, values) {
        place.left |= width < 0;
        place.width = width.unsigned_abs() as usize;
    }
    if let Some((b'.', rest)) = format.split_first() {
        *format = rest;
        let precision = take_number(format, values).unwrap_or(0);
        place.precision = usize::try_from(precision).ok();
    }
    // The C code has made every value as wide as the lengths say.
    while let Some((b'h' | b'l' | b'z' | b'j' | b't', rest)) = format.split_first() {
        *format = rest;
    }
    let Some((&conversion, rest)) = format.split_first() else {
        return;
    };
    *format = rest;

    let mut value = || values.next().unwrap_or(0);
    match conversion {
        b'%' => target.put(b"%"),
        b'd' | b'i' => {
            let number = value() as i64;
            let sign: &[u8] = match (number < 0, place.plus, place.space) {
                (true, _, _) => b"-",
                (false, true, _) => b"+",
                (false, false, true) => b" ",
                _ => b"",
            };
            put_number(target, &place, sign, number.unsigned_abs(), 10, false);
        }
        b'u' => put_number(target, &place, b"", value(), 10, false),
        b'o' => put_number(target, &place, b"", value(), 8, false),
        b'x' | b'X' => {
            let number = value();
            let before: &[u8] = match (place.prefix && number != 0, conversion) {
                (true, b'x') => b"0x",
                (true, _) => b"0X",
                _ => b"",
            };
            put_number(target, &place, before, number, 16, conversion == b'X');
        }
        b'p' => put_number(target, &place, b"0x", value(), 16, false),
        b'c' => put_padded(target, &place, b"", 0, &[value() as u8]),
        b's' => {
            let pointer = value() as usize as *const c_char;
            let text = if pointer.is_null() {
                &b"(null)"[..]
            } else {
                // SAFETY: The caller of printf has given a text that ends with a zero
                // byte for this place.
                unsafe { CStr::from_ptr(pointer) }.to_bytes()
            };
            let length = place
                .precision
                .map_or(text.len(), |most| most.min(text.len()));
            place.precision = None;
            put_padded(target, &place, b"", 0, &text[..length]);
        }
        // What is not known is written as it stands.
        other => target.put(&[b'%', other]),
    }
}

/// Writes a text as a format describes it, to a file or into a buffer of `size`
/// bytes if `buffer` is not null. Returns the length of the whole text, or -1.
///
/// # Safety
///
/// The format ends with a zero byte. There are `count` values, as the C code has
/// taken them from the arguments for this format. A buffer has room for `size`
/// bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn larix_format(
    file: c_int,
    buffer: *mut c_char,
    size: usize,
    format: *const c_char,
    values: *const u64,
    count: usize,
) -> c_int {
    // SAFETY: The caller promises a format that ends with a zero byte.
    let mut format = unsafe { CStr::from_ptr(format) }.to_bytes();
    // SAFETY: The caller promises this many values.
    let mut values = unsafe { core::slice::from_raw_parts(values, count) }
        .iter()
        .copied();
    let buffer = match buffer.is_null() {
        true => None,
        // SAFETY: The caller promises room for this many bytes.
        false => Some(unsafe { core::slice::from_raw_parts_mut(buffer.cast::<u8>(), size) }),
    };
    let mut target = Target {
        file,
        buffer,
        piece: [0; 128],
        piece_length: 0,
        length: 0,
        failed: false,
    };
    while let Some((&byte, rest)) = format.split_first() {
        format = rest;
        if byte == b'%' {
            // SAFETY: The values belong to this format, as the caller promises.
            unsafe { put_place(&mut target, &mut format, &mut values) };
        } else {
            target.put(&[byte]);
        }
    }
    target.finish()
}
