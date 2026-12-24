// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! A service for tests. All of its messages are handled by generated code.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use interfaces::calculator::{self, DivideReply, Service, SwapReply};
use larix::{Channel, Handle, println};

larix::main!(main);

struct Calculator {
    kept: SwapReply,
    notifications: u64,
    /// Whether a notification has arrived that `news` has not reported yet.
    news: bool,
    stopped: bool,
}

impl Service for Calculator {
    fn add(&mut self, a: u32, b: u32) -> u64 {
        u64::from(a) + u64::from(b)
    }

    fn divide(&mut self, a: i64, b: i16) -> DivideReply {
        let b = i64::from(b);
        match (a.checked_div(b), a.checked_rem(b)) {
            (Some(result), Some(rest)) => DivideReply {
                possible: true,
                result,
                rest: rest as i8,
            },
            _ => DivideReply {
                possible: false,
                result: 0,
                rest: 0,
            },
        }
    }

    fn swap(&mut self, small: u8, medium: u16, wide: bool) -> SwapReply {
        let new = SwapReply {
            small,
            medium,
            wide,
        };
        core::mem::replace(&mut self.kept, new)
    }

    fn notifications(&mut self) -> u64 {
        self.notifications
    }

    fn news(&mut self) -> Option<u64> {
        if !self.news {
            return None;
        }
        self.news = false;
        Some(self.notifications)
    }

    fn stop(&mut self) {
        self.stopped = true;
    }

    fn notified(&mut self, bits: u64) {
        self.notifications |= bits;
        self.news = true;
    }

    fn stopped(&self) -> bool {
        self.stopped
    }
}

fn main() {
    let channel = Channel::from(Handle::from_start(1));
    let mut calculator = Calculator {
        kept: SwapReply {
            small: 0,
            medium: 0,
            wide: false,
        },
        notifications: 0,
        news: false,
        stopped: false,
    };
    match calculator::serve(&channel, &mut calculator) {
        Ok(()) => println!("calculator: asked to end"),
        Err(error) => println!("calculator: WRONG RESULT: {error}"),
    }
}
