// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Switches the machine off. It asks the supervisor, which ends all programs first.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use unix::eprintln;

larix::main!(main);

fn main() {
    if let Err(error) = unix::shut_down() {
        eprintln!("shutdown: {error}");
        larix::exit(1);
    }
}
