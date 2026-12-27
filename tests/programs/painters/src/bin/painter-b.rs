// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! One of two programs with a window, see the library of this package.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use core::time::Duration;

use draw::Color;

larix::main!(main);

fn main() {
    // The windows appear in a fixed order, so that a test knows where each one is.
    let pause = Duration::from_millis(400);
    painters::paint("painter-b", "Window B", Color::new(40, 160, 40), pause);
}
