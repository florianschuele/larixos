// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Asks the supervisor to end the window service, and then the driver for the
//! screen, while programs have windows. The programs have to keep running, and
//! their windows have to come back.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use core::time::Duration;

use interfaces::supervisor::Client;
use larix::protocol::{CallError, Text};
use larix::{Channel, Handle, println};

larix::main!(main);

const TIME_BEFORE: Duration = Duration::from_secs(3);
const TIME_BETWEEN: Duration = Duration::from_secs(2);

fn main() {
    match run() {
        Ok(true) => println!("shaker: both were ended"),
        Ok(false) => println!("shaker: WRONG RESULT: a program cannot be ended"),
        Err(error) => println!("shaker: WRONG RESULT: {error}"),
    }
}

fn run() -> Result<bool, CallError> {
    let supervisor = Client::new(Channel::from(Handle::from_start(1)));
    let mut done = true;
    larix::sleep(TIME_BEFORE);
    for name in ["windows", "display"] {
        let name = Text::new(name).ok_or(CallError::BadMessage)?;
        done &= supervisor.end(name)?;
        larix::sleep(TIME_BETWEEN);
    }
    Ok(done)
}
