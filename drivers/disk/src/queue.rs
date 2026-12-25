// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! The queue through which a virtio driver hands requests to its device. It lies in
//! memory that both of them use, and has three parts:
//!
//! - descriptions of pieces of memory, which can be chained to form one request
//! - a ring in which the driver names the first description of each new request
//! - a ring in which the device names the requests it has finished
//!
//! This queue holds one request at a time, which is enough for a first driver. The
//! request of a disk has three pieces: what to do, the data of a block, and a byte for
//! the result.

use larix::{Error, Mapping, Memory};

/// How many descriptions the queue has. A request needs three.
pub const ENTRIES: u16 = 8;
pub const BLOCK_SIZE: usize = 512;

// Where everything is in the memory for the device. Each part has a page of its own.
const DESCRIPTIONS: usize = 0x0000;
const FROM_DRIVER: usize = 0x1000;
const FROM_DEVICE: usize = 0x2000;
const WHAT_TO_DO: usize = 0x3000;
const DATA: usize = 0x4000;
const RESULT: usize = 0x5000;
const SIZE: usize = 0x6000;

// A description: address, length, flags, and the number of the next one.
const DESCRIPTION_SIZE: usize = 16;
const HAS_NEXT: u16 = 1 << 0;
const DEVICE_WRITES: u16 = 1 << 1;

// Both rings start with flags and a counter of all entries so far. The entries follow.
const RING_COUNTER: usize = 2;
const RING_ENTRIES: usize = 4;

const WHAT_TO_DO_SIZE: u32 = 16;
const READ: u32 = 0;
const WRITE: u32 = 1;
const RESULT_GOOD: u8 = 0;
const RESULT_NONE: u8 = 0xff;

pub struct Queue {
    memory: Mapping,
    address: u64,
    /// How many requests the driver has handed over, and how many of them it has seen
    /// come back.
    sent: u16,
    seen: u16,
}

impl Queue {
    /// Lays the queue out in memory that the device can use.
    pub fn new(memory: &Memory) -> Result<Queue, Error> {
        Ok(Queue {
            memory: memory.map_writable(SIZE)?,
            address: memory.address()?,
            sent: 0,
            seen: 0,
        })
    }

    /// The physical addresses of the three parts, for the device.
    pub fn parts(&self) -> [u64; 3] {
        [DESCRIPTIONS, FROM_DRIVER, FROM_DEVICE].map(|part| self.address + part as u64)
    }

    fn describe(&mut self, number: u16, place: usize, length: u32, flags: u16) {
        let at = DESCRIPTIONS + usize::from(number) * DESCRIPTION_SIZE;
        self.memory.set::<u64>(at, self.address + place as u64);
        self.memory.set::<u32>(at + 8, length);
        self.memory.set::<u16>(at + 12, flags);
        self.memory.set::<u16>(at + 14, number + 1);
    }

    /// Puts a request for one block into the queue. With data, the block is written,
    /// otherwise it is read. The device still has to be told.
    pub fn start(&mut self, block: u64, data: Option<&[u8; BLOCK_SIZE]>) {
        self.memory
            .set::<u32>(WHAT_TO_DO, if data.is_some() { WRITE } else { READ });
        self.memory.set::<u32>(WHAT_TO_DO + 4, 0);
        self.memory.set::<u64>(WHAT_TO_DO + 8, block);
        if let Some(data) = data {
            self.memory.write_bytes(DATA, data);
        }
        self.memory.set::<u8>(RESULT, RESULT_NONE);

        let data_flags = if data.is_some() {
            HAS_NEXT
        } else {
            HAS_NEXT | DEVICE_WRITES
        };
        self.describe(0, WHAT_TO_DO, WHAT_TO_DO_SIZE, HAS_NEXT);
        self.describe(1, DATA, BLOCK_SIZE as u32, data_flags);
        self.describe(2, RESULT, 1, DEVICE_WRITES);

        // The request starts with description 0. The counter is what makes it visible.
        let entry = FROM_DRIVER + RING_ENTRIES + 2 * usize::from(self.sent % ENTRIES);
        self.memory.set::<u16>(entry, 0);
        self.sent = self.sent.wrapping_add(1);
        self.memory
            .set::<u16>(FROM_DRIVER + RING_COUNTER, self.sent);
    }

    /// Whether the device has finished the request, and if so, whether it worked.
    pub fn finished(&mut self) -> Option<bool> {
        if self.memory.get::<u16>(FROM_DEVICE + RING_COUNTER) == self.seen {
            return None;
        }
        self.seen = self.sent;
        Some(self.memory.get::<u8>(RESULT) == RESULT_GOOD)
    }

    /// The block that the last request has read.
    pub fn data(&self) -> [u8; BLOCK_SIZE] {
        let mut data = [0; BLOCK_SIZE];
        self.memory.read_bytes(DATA, &mut data);
        data
    }
}
