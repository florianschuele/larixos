// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

use core::fmt::{self, Write};

use crate::{File, errors, output};

/// Collects text, so that it goes to the output in few requests.
struct Buffer {
    file: File,
    text: [u8; 256],
    length: usize,
}

impl Buffer {
    fn flush(&mut self) {
        // There is no other place to report an error.
        let _ = self.file.write(&self.text[..self.length]);
        self.length = 0;
    }
}

impl Write for Buffer {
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

fn print_to(file: File, text: fmt::Arguments) {
    let mut buffer = Buffer {
        file,
        text: [0; 256],
        length: 0,
    };
    let _ = buffer.write_fmt(text);
    buffer.flush();
}

/// Writes text to the output of the program. Normally used through
/// [`println!`](crate::println).
pub fn print(text: fmt::Arguments) {
    print_to(output(), text);
}

/// Writes text to the place for errors of the program. Normally used through
/// [`eprintln!`](crate::eprintln).
pub fn print_error(text: fmt::Arguments) {
    print_to(errors(), text);
}

/// Writes a line to the output of the program.
#[macro_export]
macro_rules! println {
    ($($argument:tt)*) => {
        $crate::print(format_args!("{}\n", format_args!($($argument)*)))
    };
}

/// Writes a line to the place for errors of the program.
#[macro_export]
macro_rules! eprintln {
    ($($argument:tt)*) => {
        $crate::print_error(format_args!("{}\n", format_args!($($argument)*)))
    };
}
