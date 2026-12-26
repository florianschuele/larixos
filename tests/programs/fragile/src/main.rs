// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! A service that fails when it is asked to. The supervisor has to start it again, and
//! its callers must be able to go on.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use core::time::Duration;

use interfaces::fragile::{Service, serve};
use larix::{Channel, Handle, println};

larix::main!(main);

struct Fragile {
    /// When this process has started. No two of them start at the same time.
    life: u64,
    prepared: bool,
    /// Whether it holds back its answers to "hold".
    blocking: bool,
}

impl Service for Fragile {
    fn life(&mut self) -> u64 {
        assert!(!self.prepared, "asked to crash during a request");
        self.life
    }

    fn crash(&mut self) {
        panic!("asked to crash");
    }

    fn prepare(&mut self) {
        self.prepared = true;
    }

    fn block(&mut self) {
        self.blocking = true;
    }

    fn hold(&mut self) -> Option<u64> {
        (!self.blocking).then_some(self.life)
    }

    fn hang(&mut self) {
        loop {
            larix::sleep(Duration::from_secs(3600));
        }
    }
}

fn main() {
    let channel = Channel::from(Handle::from_start(1));
    let mut fragile = Fragile {
        life: larix::now().as_nanos() as u64,
        prepared: false,
        blocking: false,
    };
    if let Err(error) = serve(&channel, &mut fragile) {
        println!("fragile: WRONG RESULT: {error}");
    }
}
