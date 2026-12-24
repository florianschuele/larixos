// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! A service that sends back what it gets, for tests. The first byte of a message can ask
//! for something else. The program `ping` is written in C, so this also shows that both
//! languages understand each other.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use core::time::Duration;

use larix::{Channel, Error, Handle, Memory, Message, Received, Rights, println};

larix::main!(main);

/// What a message can ask for. The numbers are the same as in `larix.h` of the tests.
mod request {
    pub const LABEL: u8 = 1;
    pub const MEMORY: u8 = 2;
    pub const NOTIFY: u8 = 3;
    pub const SILENT: u8 = 4;
    pub const LATE: u8 = 5;
    pub const CRASH: u8 = 6;
    pub const END: u8 = 7;
}

const SHARED_SIZE: usize = 4096;

fn main() {
    let channel = Channel::from(Handle::from_start(1));
    match serve(&channel) {
        Ok(()) => println!("echo: asked to end"),
        Err(error) => println!("echo: WRONG RESULT: {error}"),
    }
}

/// Answers messages until one of them asks for the end.
fn serve(channel: &Channel) -> Result<(), Error> {
    let mut message = Message::new();
    let mut received = channel.receive(&mut message, None)?;
    loop {
        let Received::Call(caller) = received else {
            received = channel.receive(&mut message, None)?;
            continue;
        };
        match message.data().first().copied().unwrap_or(0) {
            request::LABEL => message.data_mut()[0] = message.label() as u8,
            request::MEMORY => double_numbers(&mut message)?,
            request::NOTIFY => notify(&mut message)?,
            request::SILENT => {
                received = channel.receive(&mut message, None)?;
                continue;
            }
            request::LATE => larix::sleep(Duration::from_millis(100)),
            request::CRASH => panic!("asked to crash"),
            request::END => {
                message.set_data(&[])?;
                return caller.reply(&mut message);
            }
            _ => {}
        }
        received = match caller.reply_and_receive(&mut message) {
            // The caller has not waited long enough.
            Err(Error::CallerGone) => channel.receive(&mut message, None)?,
            result => result?,
        };
    }
}

/// Doubles all numbers in memory that the caller shares, and gives it back with fewer
/// rights.
fn double_numbers(message: &mut Message) -> Result<(), Error> {
    let memory = Memory::from(message.take_handle().ok_or(Error::BadHandle)?);
    let mut numbers = memory.map_writable(SHARED_SIZE)?;
    for i in 0..SHARED_SIZE / size_of::<u32>() {
        numbers.write(i, numbers.read(i) * 2);
    }
    message.set_data(&[1])?;
    message.attach(memory.into(), Rights::READ)
}

/// Sends two notifications into the channel that the caller passes on.
fn notify(message: &mut Message) -> Result<(), Error> {
    let channel = Channel::from(message.take_handle().ok_or(Error::BadHandle)?);
    channel.notify(1 << 3)?;
    channel.notify(1 << 5)
}
