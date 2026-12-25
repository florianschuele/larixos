// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Reads files and directories through the file service. The disk of the tests is
//! filled by tools/make-data-disk.sh, which says what has to be there.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use interfaces::files::Client;
use larix::protocol::{CallError, Text};
use larix::{Channel, Handle, println};

larix::main!(main);

const MEDIUM_SIZE: u64 = 100_000;

fn main() {
    match run() {
        Ok(0) => println!("reader: all files have the right content"),
        Ok(wrong) => println!("reader: WRONG RESULT in {wrong} answers"),
        Err(error) => println!("reader: WRONG RESULT: {error}"),
    }
}

/// Opens a path. Returns a connection to the open file, whether it is a directory,
/// and its size.
fn open(files: &Client, path: &str) -> Result<Option<(Client, bool, u64)>, CallError> {
    let reply = files.open(Text::new(path).ok_or(CallError::BadMessage)?)?;
    Ok(reply.file.filter(|_| reply.found).map(|handle| {
        (
            Client::new(Channel::from(handle)),
            reply.directory,
            reply.size,
        )
    }))
}

/// Returns how many answers were wrong.
fn run() -> Result<u32, CallError> {
    let files = Client::new(Channel::from(Handle::from_start(1)));
    let mut wrong = 0;
    let mut expect = |right: bool, what: &str| {
        if !right {
            println!("reader: WRONG RESULT for {what}");
            wrong += 1;
        }
    };

    expect(
        open(&files, "/missing")?.is_none(),
        "a file that does not exist",
    );
    expect(
        open(&files, "/hello.txt/more")?.is_none(),
        "a path through a file",
    );
    expect(
        files.read(0, 10)?.count == 0,
        "reading without an open file",
    );

    let Some((hello, directory, size)) = open(&files, "/hello.txt")? else {
        return Err(CallError::BadMessage);
    };
    expect(!directory && size == 19, "a small file");
    let reply = hello.read(0, 1000)?;
    expect(
        reply.data[..reply.count as usize] == *b"Hello from a file.\n",
        "its content",
    );
    expect(hello.read(6, 4)?.data[..4] == *b"from", "a part of it");
    expect(hello.read(19, 10)?.count == 0, "its end");
    expect(!hello.entry(0)?.found, "a file as a directory");

    // A file that needs many requests. Byte number i is the letter number i % 26.
    let Some((medium, _, size)) = open(&files, "/notes/medium")? else {
        return Err(CallError::BadMessage);
    };
    expect(size == MEDIUM_SIZE, "the size of a larger file");
    let mut offset = 0;
    let mut right = true;
    loop {
        let reply = medium.read(offset, 1000)?;
        if reply.count == 0 {
            break;
        }
        for (i, byte) in reply.data[..reply.count as usize].iter().enumerate() {
            right &= *byte == b'a' + ((offset + i as u64) % 26) as u8;
        }
        offset += u64::from(reply.count);
    }
    expect(
        right && offset == MEDIUM_SIZE,
        "the content of a larger file",
    );

    // A directory with 40 files, and the two entries that every directory has.
    let Some((many, directory, _)) = open(&files, "/many")? else {
        return Err(CallError::BadMessage);
    };
    expect(directory, "a directory");
    expect(many.read(0, 10)?.count == 0, "a directory as a file");
    let mut position = 0;
    let mut names = 0;
    let mut found_last = false;
    loop {
        let entry = many.entry(position)?;
        if !entry.found {
            break;
        }
        names += 1;
        found_last |= entry.name.as_str() == "file-40";
        position = entry.next;
    }
    expect(names == 42 && found_last, "the entries of a directory");

    // After closing, the handle stands for nothing, also not for the next open file.
    hello.close()?;
    let again = open(&files, "/notes/medium")?;
    expect(again.is_some(), "opening after closing");
    expect(hello.read(0, 10)?.count == 0, "reading after closing");
    expect(medium.read(0, 10)?.count == 10, "another open file");
    Ok(wrong)
}
