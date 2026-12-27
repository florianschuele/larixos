// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Asks the driver for the clock chip for the date and the time, and says them.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use interfaces::clock::Client;
use larix::{Channel, Handle, println};

larix::main!(main);

fn main() {
    let clock = Client::new(Channel::from(Handle::from_start(1)));
    match clock.now() {
        Ok(now) if now.done => println!(
            "today: it is {}-{:02}-{:02} {:02}:{:02}:{:02}",
            now.year, now.month, now.day, now.hour, now.minute, now.second
        ),
        Ok(_) => println!("today: WRONG RESULT: the clock cannot be read"),
        Err(error) => println!("today: WRONG RESULT: {error}"),
    }
}
