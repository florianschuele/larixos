// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Reads typed lines from the console and writes to it. It uses the console through
//! the interface for files, as a program does that expects an open file.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use interfaces::files::Client;
use larix::protocol::CallError;
use larix::{Channel, Handle, println};

larix::main!(main);

fn main() {
    match run() {
        Ok(0) => println!("liner: the lines arrived as they were typed"),
        Ok(wrong) => println!("liner: WRONG RESULT in {wrong} answers"),
        Err(error) => println!("liner: WRONG RESULT: {error}"),
    }
}

fn write(console: &Client, bytes: &[u8]) -> Result<bool, CallError> {
    let mut data = [0; 1000];
    data[..bytes.len()].copy_from_slice(bytes);
    console.write(0, bytes.len() as u32, data)
}

/// Whether the next typed bytes are these, when at most `wanted` are asked for.
fn comes(console: &Client, wanted: u32, bytes: &[u8]) -> Result<bool, CallError> {
    let reply = console.read(0, wanted)?;
    Ok(reply.done && reply.data[..reply.count as usize] == *bytes)
}

/// Returns how many answers were wrong. The test types "hellp", corrects the last
/// letter, and then types a second line.
fn run() -> Result<u32, CallError> {
    let console = Client::new(Channel::from(Handle::from_start(1)));
    let mut wrong = 0;
    wrong += u32::from(!write(&console, b"liner: type two lines\n")?);
    // A line can be read in pieces, and the correction is not a part of it.
    wrong += u32::from(!comes(&console, 3, b"hel")?);
    wrong += u32::from(!comes(&console, 3, b"lo\n")?);
    // A read returns what is there, and not more.
    wrong += u32::from(!comes(&console, 1000, b"Larix!\n")?);
    console.close()?;
    wrong += u32::from(!write(&console, b"liner: the console is still there\n")?);
    Ok(wrong)
}
