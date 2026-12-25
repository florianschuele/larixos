// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Sends bytes through pipes. It uses the ends of a pipe through the interface for
//! files, as a program does that expects an open file.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use core::time::Duration;

use interfaces::files::Client;
use interfaces::pipes;
use larix::protocol::CallError;
use larix::{Channel, Error, Handle, Rights, println};

larix::main!(main);

fn main() {
    match run() {
        Ok(0) => println!("piper: everything came out as it went in"),
        Ok(wrong) => println!("piper: WRONG RESULT in {wrong} answers"),
        Err(error) => println!("piper: WRONG RESULT: {error}"),
    }
}

/// Creates a pipe. Returns its end for reading and its end for writing.
fn create(service: &pipes::Client) -> Result<Option<(Client, Client)>, CallError> {
    let reply = service.create()?;
    Ok(match (reply.reading, reply.writing) {
        (Some(reading), Some(writing)) if reply.done => Some((
            Client::new(Channel::from(reading)),
            Client::new(Channel::from(writing)),
        )),
        _ => None,
    })
}

fn write(end: &Client, bytes: &[u8]) -> Result<bool, CallError> {
    let mut data = [0; 1000];
    data[..bytes.len()].copy_from_slice(bytes);
    end.write(0, bytes.len() as u32, data)
}

/// Whether the next bytes in the pipe are these, when at most `wanted` are asked for.
fn comes(end: &Client, wanted: u32, bytes: &[u8]) -> Result<bool, CallError> {
    let reply = end.read(0, wanted)?;
    Ok(reply.done && reply.data[..reply.count as usize] == *bytes)
}

/// A piece of 1000 bytes that is different for each number.
fn piece(number: u8) -> [u8; 1000] {
    let mut data = [0; 1000];
    for (i, byte) in data.iter_mut().enumerate() {
        *byte = number.wrapping_add((i % 251) as u8);
    }
    data
}

/// Returns how many answers were wrong.
fn run() -> Result<u32, CallError> {
    let service = pipes::Client::new(Channel::from(Handle::from_start(1)));
    let mut wrong = 0;
    let mut expect = |right: bool, what: &str| {
        if !right {
            println!("piper: WRONG RESULT for {what}");
            wrong += 1;
        }
    };

    // A second handle for the end for writing, for a request with a time limit.
    let reply = service.create()?;
    let (Some(reading), Some(writing)) = (reply.reading, reply.writing) else {
        return Err(CallError::BadMessage);
    };
    let second = Channel::from(writing.copy(Rights::CALL)?);
    let impatient = Client::with_limit(second, Duration::from_millis(200));
    let reading = Client::new(Channel::from(reading));
    let writing = Client::new(Channel::from(writing));

    // Bytes come out in the order in which they went in, in pieces of any size.
    expect(write(&writing, b"one ")?, "writing");
    expect(write(&writing, b"two")?, "writing again");
    expect(comes(&reading, 2, b"on")?, "a part of what was written");
    expect(comes(&reading, 1000, b"e two")?, "the rest");
    expect(comes(&reading, 0, b"")?, "reading nothing");

    // Each end has its own direction, and no end allows to create pipes.
    expect(!write(&reading, b"x")?, "writing into the end for reading");
    expect(
        !writing.read(0, 10)?.done,
        "reading from the end for writing",
    );

    // A pipe holds two pieces of this size. The third one waits until there is room,
    // which this program sees as a time limit that is over. The piece goes in
    // later all the same.
    expect(writing.write(0, 1000, piece(1))?, "the first large piece");
    expect(writing.write(0, 1000, piece(2))?, "the second large piece");
    expect(
        impatient.write(0, 1000, piece(3)) == Err(CallError::Kernel(Error::TimeOver)),
        "a piece that has to wait",
    );
    for number in 1..=3 {
        let reply = reading.read(0, 1000)?;
        expect(
            reply.done && reply.count == 1000 && reply.data == piece(number),
            "a large piece",
        );
    }

    // After the end for writing is closed, the rest comes out, and then the end.
    expect(write(&writing, b"last")?, "the last piece");
    writing.close()?;
    expect(!write(&writing, b"x")?, "writing after closing");
    expect(comes(&reading, 1000, b"last")?, "the rest after closing");
    expect(comes(&reading, 1000, b"")?, "the end of the pipe");
    reading.close()?;
    expect(!reading.read(0, 10)?.done, "reading after closing");

    // Nobody can write into a pipe that nobody reads.
    let Some((reading, writing)) = create(&service)? else {
        return Err(CallError::BadMessage);
    };
    reading.close()?;
    expect(!write(&writing, b"x")?, "writing without a reader");
    expect(!reading.read(0, 10)?.done, "reading from a closed end");
    writing.close()?;

    // There is a largest number of pipes, and a closed pipe makes room for a new one.
    let mut most = 0;
    let mut last = None;
    while let Some(ends) = create(&service)? {
        last = Some(ends);
        most += 1;
    }
    expect(most == 8, "the largest number of pipes");
    if let Some((reading, writing)) = last {
        reading.close()?;
        expect(create(&service)?.is_none(), "a pipe that is half closed");
        writing.close()?;
        expect(create(&service)?.is_some(), "a new pipe after closing");
    }
    Ok(wrong)
}
