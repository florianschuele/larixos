// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

use crate::{Error, File};

/// The longest line that comes in one piece.
pub const LONGEST_LINE: usize = 255;

/// Gives out a file line by line. A file on a disk returns as many bytes as are asked
/// for, the console at most one line and a pipe what is in it, so the lines are cut
/// here.
#[derive(Debug)]
pub struct Lines {
    file: File,
    /// The bytes that are read and not given out yet are from `start` to `end`.
    read: [u8; 2 * LONGEST_LINE],
    start: usize,
    end: usize,
}

impl Lines {
    /// Reads this file from where it is now.
    pub fn new(file: File) -> Lines {
        Lines {
            file,
            read: [0; 2 * LONGEST_LINE],
            start: 0,
            end: 0,
        }
    }

    /// Copies the next line into the buffer, without the byte that ends it, and
    /// returns its length. Returns `None` at the end of the file. A line that is too
    /// long comes in several pieces.
    pub fn next_line(&mut self, line: &mut [u8; LONGEST_LINE]) -> Result<Option<usize>, Error> {
        loop {
            let waiting = &self.read[self.start..self.end];
            let found = waiting.iter().position(|&byte| byte == b'\n');
            let (length, used) = match found {
                Some(length) if length <= LONGEST_LINE => (length, length + 1),
                None if waiting.len() < LONGEST_LINE => {
                    // The line is not complete yet. Its start moves to the front, so
                    // that there is room for the rest.
                    self.read.copy_within(self.start..self.end, 0);
                    self.end -= self.start;
                    self.start = 0;
                    let count = self.file.read(&mut self.read[self.end..])?;
                    self.end += count;
                    if count != 0 {
                        continue;
                    }
                    // The last line of a file can end without the byte for it.
                    if self.end == 0 {
                        return Ok(None);
                    }
                    (self.end, self.end)
                }
                _ => (LONGEST_LINE, LONGEST_LINE),
            };
            line[..length].copy_from_slice(&self.read[self.start..self.start + length]);
            self.start += used;
            return Ok(Some(length));
        }
    }

    /// Gives the file back, for example to close it. Bytes that were read ahead are
    /// lost.
    pub fn into_file(self) -> File {
        self.file
    }
}
