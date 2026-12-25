// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Lets the supervisor end the file service while files are open. The handles for
//! them stand for nothing afterwards, also not for files that are opened later. What
//! was written before is on the disk, and the files can be opened again.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use interfaces::files::Client;
use interfaces::supervisor;
use larix::protocol::{CallError, Text};
use larix::{Channel, Handle, println};

larix::main!(main);

fn main() {
    match run() {
        Ok(0) => println!("reopener: the files were there again"),
        Ok(wrong) => println!("reopener: WRONG RESULT in {wrong} answers"),
        Err(error) => println!("reopener: WRONG RESULT: {error}"),
    }
}

fn text<const SIZE: usize>(text: &str) -> Result<Text<SIZE>, CallError> {
    Text::new(text).ok_or(CallError::BadMessage)
}

fn open(files: &Client, path: &str, write: bool) -> Result<Client, CallError> {
    let reply = files.open(text(path)?, write)?;
    let handle = reply.file.filter(|_| reply.found);
    Ok(Client::new(Channel::from(
        handle.ok_or(CallError::BadMessage)?,
    )))
}

fn write(file: &Client, offset: u64, bytes: &[u8]) -> Result<bool, CallError> {
    let mut data = [0; 1000];
    data[..bytes.len()].copy_from_slice(bytes);
    file.write(offset, bytes.len() as u32, data)
}

/// Whether a file starts with these bytes and ends behind them.
fn contains(file: &Client, bytes: &[u8]) -> Result<bool, CallError> {
    let reply = file.read(0, 1000)?;
    Ok(reply.done && reply.data[..reply.count as usize] == *bytes)
}

/// Returns how many answers were wrong.
fn run() -> Result<u32, CallError> {
    let files = Client::new(Channel::from(Handle::from_start(1)));
    let supervisor = supervisor::Client::new(Channel::from(Handle::from_start(2)));
    let mut wrong = 0;
    let mut expect = |right: bool, what: &str| {
        if !right {
            println!("reopener: WRONG RESULT for {what}");
            wrong += 1;
        }
    };

    let hello = open(&files, "/hello.txt", false)?;
    let many = open(&files, "/many", false)?;
    let reply = files.create(text("/notes/new")?)?;
    let new = Client::new(Channel::from(reply.file.ok_or(CallError::BadMessage)?));
    expect(write(&new, 0, b"before")?, "writing before the end");
    expect(many.entry(0)?.found, "a directory before the end");

    // The next request waits until a new process of the file service receives it.
    expect(supervisor.end(text("files")?)?, "ending the file service");
    let medium = open(&files, "/notes/medium", false)?;
    expect(medium.read(0, 10)?.count == 10, "a file after the end");

    // The new file is the first one that the new process has opened, as the first
    // old one was for the old process. The old handles still stand for nothing.
    expect(!hello.read(0, 10)?.done, "reading with an old handle");
    expect(
        !write(&new, 6, b" and after")?,
        "writing with an old handle",
    );
    expect(!many.entry(0)?.done, "a directory with an old handle");
    hello.close()?;
    expect(medium.read(0, 10)?.done, "closing with an old handle");

    // What was written is there, and the work goes on with new handles.
    let new = open(&files, "/notes/new", true)?;
    expect(contains(&new, b"before")?, "the content from before");
    expect(write(&new, 6, b" and after")?, "writing again");
    expect(contains(&new, b"before and after")?, "the whole content");
    let hello = open(&files, "/hello.txt", false)?;
    expect(contains(&hello, b"Hello from a file.\n")?, "an old file");
    Ok(wrong)
}
