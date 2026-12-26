// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Asks the supervisor to end each driver several times, while other programs use the
//! disk.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use core::time::Duration;

use interfaces::supervisor::Client;
use larix::protocol::{CallError, Text};
use larix::{Channel, Handle, println};

larix::main!(main);

/// The supervisor gives up on a program that fails more often than this in a short
/// time.
const TIMES: u32 = 3;
const DRIVERS: [&str; 3] = ["disk", "pci", "keyboard"];

/// Longer than the longest pause before a driver starts again. The test types only
/// after the message that follows it, when the keyboard driver is ready again.
const TIME_AFTER: Duration = Duration::from_secs(1);
const TIME_BETWEEN: Duration = Duration::from_millis(700);

fn main() {
    match run() {
        Ok(true) => println!("breaker: each driver was ended {TIMES} times"),
        Ok(false) => println!("breaker: WRONG RESULT: a driver cannot be ended"),
        Err(error) => println!("breaker: WRONG RESULT: {error}"),
    }
}

fn run() -> Result<bool, CallError> {
    let supervisor = Client::new(Channel::from(Handle::from_start(1)));
    let mut done = true;
    for driver in DRIVERS {
        let name = Text::new(driver).ok_or(CallError::BadMessage)?;
        for _ in 0..TIMES {
            larix::sleep(TIME_BETWEEN);
            done &= supervisor.end(name)?;
        }
    }
    larix::sleep(TIME_AFTER);
    let missing = Text::new("missing").ok_or(CallError::BadMessage)?;
    Ok(done && !supervisor.end(missing)?)
}
