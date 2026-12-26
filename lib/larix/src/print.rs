// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

use core::fmt::{self, Write};

use crate::interface::{self, LONGEST_PRINT};

/// Collects text, so that the kernel gets it in one piece. Otherwise, the output of
/// another program could appear in the middle of a line.
struct Output {
    text: [u8; LONGEST_PRINT],
    length: usize,
}

impl Output {
    fn flush(&mut self) {
        // There is no other place to report an error.
        let _ = interface::print(&self.text[..self.length]);
        self.length = 0;
    }
}

impl Write for Output {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        for byte in text.bytes() {
            if self.length == self.text.len() {
                self.flush();
            }
            self.text[self.length] = byte;
            self.length += 1;
        }
        Ok(())
    }
}

/// Prints text. Normally used through [`println!`](crate::println).
pub fn print(text: fmt::Arguments) {
    let mut output = Output {
        text: [0; LONGEST_PRINT],
        length: 0,
    };
    let _ = output.write_fmt(text);
    output.flush();
}

/// Prints bytes as they are. They do not have to be text.
pub fn print_bytes(bytes: &[u8]) {
    for piece in bytes.chunks(LONGEST_PRINT) {
        // There is no other place to report an error.
        let _ = interface::print(piece);
    }
}

/// Prints a line, for finding errors.
#[macro_export]
macro_rules! println {
    ($($argument:tt)*) => {
        $crate::print(format_args!("{}\n", format_args!($($argument)*)))
    };
}
