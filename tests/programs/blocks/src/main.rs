// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Writes blocks to the disk and reads them back, through the interface of the disk
//! driver.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use interfaces::disk::Client;
use larix::protocol::CallError;
use larix::{Channel, Handle, println};

larix::main!(main);

const BLOCK_SIZE: usize = 512;

fn main() {
    match run() {
        Ok(0) => println!("blocks: everything that was written came back"),
        Ok(wrong) => println!("blocks: WRONG RESULT in {wrong} answers"),
        Err(error) => println!("blocks: WRONG RESULT: {error}"),
    }
}

/// A block whose content depends on its number and on a second value, so that no two
/// of them are the same.
fn pattern(block: u64, round: u8) -> [u8; BLOCK_SIZE] {
    let mut data = [0; BLOCK_SIZE];
    for (i, byte) in data.iter_mut().enumerate() {
        *byte = (i as u64 * 7 + block * 13) as u8 ^ round;
    }
    data
}

/// Returns how many answers were wrong.
fn run() -> Result<u32, CallError> {
    let disk = Client::new(Channel::from(Handle::from_start(1)));
    let mut wrong = 0;
    let mut expect = |right: bool, what: &str| {
        if !right {
            println!("blocks: WRONG RESULT for {what}");
            wrong += 1;
        }
    };

    let size = disk.size()?;
    expect(size.block_size as usize == BLOCK_SIZE, "size of a block");
    expect(size.blocks == 32768, "size of the disk");
    let last = size.blocks - 1;

    // The disk has content, which this test overwrites in some places. The virtual
    // machine forgets that when it ends.
    let untouched = disk.read(3)?;
    expect(untouched.done, "reading before any writing");

    // Blocks at both ends and in the middle, written in one order and read in another.
    let blocks = [0, 1, 2, 1000, 20000, last - 1, last];
    for block in blocks {
        expect(disk.write(block, pattern(block, 0))?, "writing");
    }
    for block in blocks.into_iter().rev() {
        let reply = disk.read(block)?;
        expect(
            reply.done && reply.data == pattern(block, 0),
            "reading what was written",
        );
    }
    // Writing again replaces the content, and leaves the neighbours alone.
    expect(disk.write(1, pattern(1, 0x55))?, "writing again");
    expect(disk.read(1)?.data == pattern(1, 0x55), "new content");
    expect(disk.read(0)?.data == pattern(0, 0), "block before it");
    expect(disk.read(2)?.data == pattern(2, 0), "block behind it");
    expect(
        disk.read(3)?.data == untouched.data,
        "block that was never written",
    );

    // Blocks that the disk does not have.
    expect(!disk.read(size.blocks)?.done, "reading behind the end");
    expect(
        !disk.write(size.blocks, pattern(0, 0))?,
        "writing behind the end",
    );
    expect(!disk.read(u64::MAX)?.done, "reading an enormous block");

    // Many blocks in a row.
    for block in 5000..5200 {
        expect(disk.write(block, pattern(block, 1))?, "writing many blocks");
    }
    for block in 5000..5200 {
        expect(
            disk.read(block)?.data == pattern(block, 1),
            "reading many blocks",
        );
    }
    Ok(wrong)
}
