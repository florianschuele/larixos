// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Asks the supervisor to end the window service and the driver for the screen
//! several times, at different moments, while programs have windows. The programs have to keep running, and
//! their windows have to come back.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use core::time::Duration;

use interfaces::supervisor::Client;
use larix::protocol::{CallError, Text};
use larix::{Channel, Handle, println};

larix::main!(main);

/// Which program is ended, and how long after the one before it, in milliseconds.
/// The pauses differ, so that the ends come at different moments of the work of the
/// others: while the window service starts, while a program creates its window
/// again, and shortly after the other one of the two was ended. The supervisor
/// gives up on a program that fails more often than three times in a short time.
const ENDS: [(&str, u64); 6] = [
    ("windows", 3000),
    ("display", 1300),
    ("display", 150),
    ("windows", 40),
    ("windows", 700),
    ("display", 5),
];
/// Enough for everything to be back.
const TIME_AFTER: Duration = Duration::from_secs(3);

fn main() {
    match run() {
        Ok(true) => println!("shaker: each one was ended 3 times"),
        Ok(false) => println!("shaker: WRONG RESULT: a program cannot be ended"),
        Err(error) => println!("shaker: WRONG RESULT: {error}"),
    }
}

fn run() -> Result<bool, CallError> {
    let supervisor = Client::new(Channel::from(Handle::from_start(1)));
    let mut done = true;
    for (name, pause) in ENDS {
        larix::sleep(Duration::from_millis(pause));
        let name = Text::new(name).ok_or(CallError::BadMessage)?;
        done &= supervisor.end(name)?;
    }
    larix::sleep(TIME_AFTER);
    Ok(done)
}
