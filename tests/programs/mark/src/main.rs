// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Writes its first argument where the kernel writes its messages, which is the serial
//! port. A test that types into a terminal in a window runs it there, to see on
//! the serial port how far the commands have got: the terminal itself shows its
//! text on the screen only.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use larix::println;

larix::main!(main);

fn main() {
    let word = larix::arguments().nth(1).unwrap_or("");
    println!("mark: {word}");
}
