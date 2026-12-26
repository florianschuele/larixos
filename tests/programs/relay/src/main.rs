// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! A service between a program and the service `fragile`. While it waits for an
//! answer from there, it cannot answer anybody, also not the supervisor. The
//! supervisor must not take that for hanging.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use core::time::Duration;

use interfaces::fragile::Client;
use interfaces::relay::{Service, ThroughReply, serve};
use larix::{Channel, Handle, println};

larix::main!(main);

struct Relay {
    below: Client,
    /// When this process has started. No two of them start at the same time.
    life: u64,
}

impl Service for Relay {
    fn life(&mut self) -> u64 {
        self.life
    }

    fn block(&mut self) -> bool {
        self.below.block().is_ok()
    }

    fn through(&mut self) -> ThroughReply {
        let answer = self.below.hold();
        ThroughReply {
            done: answer.is_ok(),
            number: answer.unwrap_or(0),
        }
    }

    fn hang(&mut self) {
        loop {
            larix::sleep(Duration::from_secs(3600));
        }
    }
}

fn main() {
    let channel = Channel::from(Handle::from_start(1));
    let mut relay = Relay {
        below: Client::new(Channel::from(Handle::from_start(2))),
        life: larix::now().as_nanos() as u64,
    };
    if let Err(error) = serve(&channel, &mut relay) {
        println!("relay: WRONG RESULT: {error}");
    }
}
