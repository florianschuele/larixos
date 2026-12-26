// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Copies a file again and again for a few seconds, and compares each copy with the
//! original. Meanwhile, the program `breaker` ends the disk driver and the bus driver
//! several times. The copies have to be right all the same.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use core::fmt::Write;
use core::time::Duration;

use interfaces::files::Client;
use larix::protocol::{CallError, Text};
use larix::{Channel, Handle, println};

larix::main!(main);

/// Longer than the program `breaker` needs for all of its work. The test types its
/// keys when this program has ended.
const TIME: Duration = Duration::from_secs(9);
const ORIGINAL: &str = "/notes/medium";

fn main() {
    match run() {
        Ok(true) => println!("copier: all copies have the right content"),
        Ok(false) => println!("copier: WRONG RESULT: a copy has another content"),
        Err(error) => println!("copier: WRONG RESULT: {error}"),
    }
}

/// A text of limited length that `write!` can fill.
struct Name {
    bytes: [u8; 32],
    length: usize,
}

impl Write for Name {
    fn write_str(&mut self, text: &str) -> core::fmt::Result {
        let end = self.length + text.len();
        self.bytes
            .get_mut(self.length..end)
            .ok_or(core::fmt::Error)?
            .copy_from_slice(text.as_bytes());
        self.length = end;
        Ok(())
    }
}

fn open(files: &Client, path: Text<255>) -> Result<Client, CallError> {
    let reply = files.open(path, false)?;
    let handle = reply.file.filter(|_| reply.found);
    Ok(Client::new(Channel::from(
        handle.ok_or(CallError::BadMessage)?,
    )))
}

/// Copies the original to a new file. Returns whether everything was written.
fn copy(files: &Client, original: &Client, path: Text<255>) -> Result<bool, CallError> {
    let reply = files.create(path)?;
    let Some(handle) = reply.file.filter(|_| reply.done) else {
        return Ok(false);
    };
    let copy = Client::new(Channel::from(handle));
    let mut offset = 0;
    let mut done = true;
    loop {
        let piece = original.read(offset, 1000)?;
        if !piece.done {
            return Ok(false);
        }
        if piece.count == 0 {
            break;
        }
        done &= copy.write(offset, piece.count, piece.data)?;
        offset += u64::from(piece.count);
    }
    copy.close()?;
    Ok(done)
}

/// Whether two files have the same content.
fn same(first: &Client, second: &Client) -> Result<bool, CallError> {
    let mut offset = 0;
    loop {
        let one = first.read(offset, 1000)?;
        let other = second.read(offset, 1000)?;
        if !one.done || !other.done || one.count != other.count || one.data != other.data {
            return Ok(false);
        }
        if one.count == 0 {
            return Ok(true);
        }
        offset += u64::from(one.count);
    }
}

fn run() -> Result<bool, CallError> {
    let files = Client::new(Channel::from(Handle::from_start(1)));
    let original = open(&files, Text::new(ORIGINAL).ok_or(CallError::BadMessage)?)?;

    let mut right = true;
    let mut copies = 0;
    while larix::now() < TIME {
        let mut name = Name {
            bytes: [0; 32],
            length: 0,
        };
        write!(name, "/notes/copy-{copies}").map_err(|_| CallError::BadMessage)?;
        let path = Text::from_bytes(&name.bytes[..name.length]).ok_or(CallError::BadMessage)?;
        right &= copy(&files, &original, path)?;
        let copy = open(&files, path)?;
        right &= same(&original, &copy)?;
        copy.close()?;
        copies += 1;
    }
    println!("copier: {copies} copies");
    Ok(right)
}
