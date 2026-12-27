// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! The driver for the clock chip of a PC, which knows the date and the time of day
//! (D16). The chip has numbered registers behind two ports: the number goes to the
//! first port, and the value is read from the second one.
//!
//! The chip counts once a second, and its registers are not reliable in that
//! moment. So the driver waits until the chip says that it is not counting, and
//! reads everything twice until both times are the same.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use interfaces::clock::{NowReply, Service, serve};
use larix::{Channel, Error, Handle, Ports, println};

larix::main!(main);

const NUMBER_PORT: u16 = 0x70;
const VALUE_PORT: u16 = 0x71;

const SECOND: u8 = 0x00;
const MINUTE: u8 = 0x02;
const HOUR: u8 = 0x04;
const DAY: u8 = 0x07;
const MONTH: u8 = 0x08;
const YEAR: u8 = 0x09;
const STATUS_A: u8 = 0x0a;
const STATUS_B: u8 = 0x0b;

/// In status A: the chip is counting at the moment.
const COUNTING: u8 = 1 << 7;
/// In status B: the hours go to 23, and the values are plain numbers. Without the
/// second bit, each half of a byte is one decimal digit.
const HOURS_TO_23: u8 = 1 << 1;
const PLAIN_NUMBERS: u8 = 1 << 2;
/// In the hour, if the hours go to 12 only: it is afternoon.
const AFTERNOON: u8 = 1 << 7;

/// The chip has two digits for the year. This driver was written in this century.
const CENTURY: u16 = 2000;
/// How often the driver looks whether the chip has stopped counting, and how often
/// it reads until two readings are the same.
const MOST_TRIES: u32 = 100_000;

struct Clock {
    ports: Ports,
}

impl Clock {
    fn register(&self, number: u8) -> Result<u8, Error> {
        self.ports.write(NUMBER_PORT, number)?;
        self.ports.read(VALUE_PORT)
    }

    /// The six values as the chip has them, read while it is not counting.
    fn raw(&self) -> Result<[u8; 6], Error> {
        for _ in 0..MOST_TRIES {
            if self.register(STATUS_A)? & COUNTING == 0 {
                break;
            }
        }
        let mut values = [0; 6];
        for (value, number) in values
            .iter_mut()
            .zip([YEAR, MONTH, DAY, HOUR, MINUTE, SECOND])
        {
            *value = self.register(number)?;
        }
        Ok(values)
    }

    fn now(&self) -> Result<NowReply, Error> {
        let mut values = self.raw()?;
        for _ in 0..MOST_TRIES {
            let again = self.raw()?;
            if again == values {
                break;
            }
            values = again;
        }
        let status = self.register(STATUS_B)?;
        let [year, month, day, mut hour, minute, second] = values;
        let afternoon = status & HOURS_TO_23 == 0 && hour & AFTERNOON != 0;
        hour &= !AFTERNOON;
        let number = |value: u8| {
            if status & PLAIN_NUMBERS != 0 {
                value
            } else {
                (value >> 4) * 10 + (value & 0xf)
            }
        };
        let mut hour = number(hour);
        // With hours to 12, the hour 12 is the first one of each half of the day.
        if status & HOURS_TO_23 == 0 {
            hour = hour % 12 + if afternoon { 12 } else { 0 };
        }
        Ok(NowReply {
            done: true,
            year: CENTURY + u16::from(number(year)),
            month: number(month),
            day: number(day),
            hour,
            minute: number(minute),
            second: number(second),
        })
    }
}

impl Service for Clock {
    fn now(&mut self) -> NowReply {
        Clock::now(self).unwrap_or(NowReply {
            done: false,
            year: 0,
            month: 0,
            day: 0,
            hour: 0,
            minute: 0,
            second: 0,
        })
    }
}

fn main() {
    let mut clock = Clock {
        ports: Ports::from(Handle::from_start(1)),
    };
    let channel = Channel::from(Handle::from_start(2));
    println!("clock: ready");
    if let Err(error) = serve(&channel, &mut clock) {
        println!("clock: stopped, because {error}");
        larix::exit(1);
    }
}
