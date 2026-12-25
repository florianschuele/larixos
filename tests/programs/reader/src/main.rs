// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Reads and changes files and directories through the file service. The disk of the
//! tests is filled by tools/make-data-disk.sh, which says what has to be there.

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
    open_for(files, path, false)
}

fn open_for(
    files: &Client,
    path: &str,
    write: bool,
) -> Result<Option<(Client, bool, u64)>, CallError> {
    let reply = files.open(text(path)?, write)?;
    Ok(reply.file.filter(|_| reply.found).map(|handle| {
        (
            Client::new(Channel::from(handle)),
            reply.directory,
            reply.size,
        )
    }))
}

fn text(path: &str) -> Result<Text<255>, CallError> {
    Text::new(path).ok_or(CallError::BadMessage)
}

/// Creates a file. Returns a connection to it, if that worked.
fn create(files: &Client, path: &str) -> Result<Option<Client>, CallError> {
    let reply = files.create(text(path)?)?;
    Ok(reply
        .file
        .filter(|_| reply.done)
        .map(|handle| Client::new(Channel::from(handle))))
}

/// Writes a few bytes to an open file.
fn write(file: &Client, offset: u64, bytes: &[u8]) -> Result<bool, CallError> {
    let mut data = [0; 1000];
    data[..bytes.len()].copy_from_slice(bytes);
    file.write(offset, bytes.len() as u32, data)
}

/// Byte number i of a test file is the letter number i % 26.
fn letters(offset: u64) -> [u8; 1000] {
    let mut data = [0; 1000];
    for (i, byte) in data.iter_mut().enumerate() {
        *byte = b'a' + ((offset + i as u64) % 26) as u8;
    }
    data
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
    expect(!files.read(0, 10)?.done, "reading without an open file");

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
    let end = hello.read(19, 10)?;
    expect(end.done && end.count == 0, "its end");
    expect(!hello.entry(0)?.done, "a file as a directory");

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
    expect(!many.read(0, 10)?.done, "a directory as a file");
    let mut position = 0;
    let mut names = 0;
    let mut found_last = false;
    loop {
        let entry = many.entry(position)?;
        if !entry.found {
            expect(entry.done, "the end of a directory");
            break;
        }
        names += 1;
        found_last |= entry.name.as_str() == "file-40";
        position = entry.next;
    }
    expect(names == 42 && found_last, "the entries of a directory");

    // Writing needs a handle that allows it. Other handles for the file see the change.
    expect(!write(&hello, 0, b"x")?, "writing without the right");
    expect(
        open_for(&files, "/many", true)?.is_none(),
        "a directory for writing",
    );
    let Some((writer, _, _)) = open_for(&files, "/hello.txt", true)? else {
        return Err(CallError::BadMessage);
    };
    expect(write(&writer, 6, b"FROM")?, "writing into a file");
    expect(write(&writer, 19, b"More.\n")?, "writing behind its end");
    expect(!writer.write(0, 1001, [0; 1000])?, "writing too much");
    let reply = hello.read(0, 1000)?;
    expect(
        reply.data[..reply.count as usize] == *b"Hello FROM a file.\nMore.\n",
        "the content after writing",
    );
    writer.close()?;
    expect(!write(&writer, 0, b"x")?, "writing after closing");

    // A new file that needs many requests.
    let Some(new) = create(&files, "/notes/new")? else {
        return Err(CallError::BadMessage);
    };
    expect(create(&files, "/notes/new")?.is_none(), "creating it twice");
    expect(
        create(&files, "/missing/new")?.is_none(),
        "creating in a directory that does not exist",
    );
    let mut right = true;
    for offset in (0..50_000).step_by(1000) {
        right &= new.write(offset, 1000, letters(offset))?;
    }
    for offset in (0..50_000).step_by(1000) {
        let reply = new.read(offset, 1000)?;
        right &= reply.count == 1000 && reply.data == letters(offset);
    }
    expect(right, "the content of a new file");
    let size = open(&files, "/notes/new")?.map(|(_, _, size)| size);
    expect(size == Some(50_000), "the size of a new file");

    // An open file stays. The handle of a file is not enough to remove another one.
    expect(!files.remove(text("/notes/new")?)?, "removing an open file");
    expect(
        !new.remove(text("/many/file-1")?)?,
        "removing through an open file",
    );
    expect(
        open(&new, "/hello.txt")?.is_none(),
        "opening through a file",
    );

    // Directories, which have to be empty to be removed.
    expect(
        files.create_directory(text("/notes/more")?)?,
        "creating a directory",
    );
    expect(
        !files.create_directory(text("/notes/more")?)?,
        "creating it twice",
    );
    let Some(inner) = create(&files, "/notes/more/inner")? else {
        return Err(CallError::BadMessage);
    };
    expect(write(&inner, 0, b"inside")?, "a file in a new directory");
    inner.close()?;
    expect(
        !files.remove_directory(text("/notes/more")?)?,
        "removing a directory that is not empty",
    );
    expect(
        !files.remove(text("/notes/more")?)?,
        "a directory as a file",
    );
    expect(files.remove(text("/notes/more/inner")?)?, "removing a file");
    expect(!files.remove(text("/notes/more/inner")?)?, "removing twice");
    expect(
        files.remove_directory(text("/notes/more")?)?,
        "removing a directory",
    );
    expect(open(&files, "/notes/more")?.is_none(), "what was removed");

    // After closing, the handle stands for nothing, also not for the next open file.
    hello.close()?;
    let again = open(&files, "/notes/medium")?;
    expect(again.is_some(), "opening after closing");
    expect(!hello.read(0, 10)?.done, "reading after closing");
    expect(medium.read(0, 10)?.count == 10, "another open file");
    Ok(wrong)
}
