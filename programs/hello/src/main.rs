// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! The first program that runs on LarixOS.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use larix::println;

larix::main!(main);

fn main() {
    let time = larix::now();
    println!(
        "Hello from the first program in Rust, {} ms after the start",
        time.as_millis()
    );
}
