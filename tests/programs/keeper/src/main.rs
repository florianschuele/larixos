// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Checks that a file keeps its content when the machine is restarted. During the
//! first start, the file does not exist, and this program creates and fills it. During
//! the second start, it compares the content.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use interfaces::files::Client;
use larix::protocol::{CallError, Text};
use larix::{Channel, Handle, println};

larix::main!(main);

const PATH: &str = "/notes/kept";
const SIZE: u64 = 300_000;

fn main() {
    if let Err(error) = run() {
        println!("keeper: WRONG RESULT: {error}");
    }
}

/// Byte number i of the file is the letter number (i + i / 1000) % 26, so that the
/// pieces differ from each other.
fn letters(offset: u64) -> [u8; 1000] {
    let mut data = [0; 1000];
    for (i, byte) in data.iter_mut().enumerate() {
        let position = offset + i as u64;
        *byte = b'a' + ((position + position / 1000) % 26) as u8;
    }
    data
}

fn run() -> Result<(), CallError> {
    let files = Client::new(Channel::from(Handle::from_start(1)));
    let path = Text::new(PATH).ok_or(CallError::BadMessage)?;

    let reply = files.open(path, false)?;
    let Some(handle) = reply.file.filter(|_| reply.found) else {
        let reply = files.create(path)?;
        let Some(handle) = reply.file.filter(|_| reply.done) else {
            println!("keeper: WRONG RESULT: the file cannot be created");
            return Ok(());
        };
        let file = Client::new(Channel::from(handle));
        let mut done = true;
        for offset in (0..SIZE).step_by(1000) {
            done &= file.write(offset, 1000, letters(offset))?;
        }
        if done {
            println!("keeper: the file is written");
        } else {
            println!("keeper: WRONG RESULT: the file cannot be written");
        }
        return Ok(());
    };

    let file = Client::new(Channel::from(handle));
    let mut same = reply.size == SIZE;
    for offset in (0..SIZE).step_by(1000) {
        let reply = file.read(offset, 1000)?;
        same &= reply.done && reply.count == 1000 && reply.data == letters(offset);
    }
    if same {
        println!("keeper: the file has kept its content");
    } else {
        println!("keeper: WRONG RESULT: the file has another content");
    }
    Ok(())
}
