// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Asks the supervisor to end the disk driver, several times and while other programs
//! use the disk.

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
const TIME_BETWEEN: Duration = Duration::from_millis(700);

fn main() {
    match run() {
        Ok(true) => println!("breaker: the disk driver was ended {TIMES} times"),
        Ok(false) => println!("breaker: WRONG RESULT: the disk driver cannot be ended"),
        Err(error) => println!("breaker: WRONG RESULT: {error}"),
    }
}

fn run() -> Result<bool, CallError> {
    let supervisor = Client::new(Channel::from(Handle::from_start(1)));
    let name = Text::new("disk").ok_or(CallError::BadMessage)?;
    let mut done = true;
    for _ in 0..TIMES {
        larix::sleep(TIME_BETWEEN);
        done &= supervisor.end(name)?;
    }
    let missing = Text::new("missing").ok_or(CallError::BadMessage)?;
    Ok(done && !supervisor.end(missing)?)
}
