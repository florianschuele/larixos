// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Tells what it was started with: it writes its arguments to its output, reads a
//! line from its input and writes that line to its place for errors. The program
//! `launcher` starts it from the disk.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

larix::main!(main);

/// The result of the program, so that the one that waits for it can tell it from
/// every other end.
const RESULT: u8 = 7;

fn main() {
    for (number, argument) in larix::arguments().enumerate() {
        unix::println!("teller: argument {number} is {argument}");
    }
    let mut line = [0; 100];
    let mut errors = unix::errors();
    match unix::input().read(&mut line) {
        Ok(count) => {
            let _ = errors.write(b"teller: read the line ");
            let _ = errors.write(&line[..count]);
        }
        Err(_) => {
            let _ = errors.write(b"teller: WRONG RESULT: cannot read\n");
        }
    }
    larix::exit(RESULT);
}
