// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Says that it runs, and then never ends by itself. The test for Ctrl+C starts it
//! from the shell.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use core::time::Duration;

larix::main!(main);

fn main() {
    unix::println!("endless: running");
    loop {
        larix::sleep(Duration::from_millis(100));
    }
}
