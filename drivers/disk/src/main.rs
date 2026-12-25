// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! A driver for the disks of virtual machines, which follow the virtio standard. Such
//! a disk is a PCI device.
//!
//! The driver works on one block at a time. A request for a block is handed to the
//! device, and its caller waits until the device interrupts.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

mod device;
mod queue;

use device::{Device, Problem};
use interfaces::disk::{ReadReply, Service, SizeReply, serve};
use larix::{Channel, Handle, Interrupts, Memory, println};
use queue::{BLOCK_SIZE, Queue};

larix::main!(main);

/// What the supervisor gives to the driver of a PCI device, in this order: its
/// interrupt line, its own channel, the bus driver, memory that the device can use,
/// and then the areas of registers that the device has.
mod handle {
    pub const LINE: u64 = 1;
    pub const CHANNEL: u64 = 2;
    pub const BUS: u64 = 3;
    pub const MEMORY: u64 = 4;
    pub const FIRST_AREA: u64 = 5;
}

/// The bit of the notification for an interrupt.
const INTERRUPT: u64 = 1;

/// What the device is working on.
#[derive(PartialEq, Eq)]
struct Operation {
    block: u64,
    /// The data to write. `None` for reading.
    data: Option<[u8; BLOCK_SIZE]>,
}

struct Disk {
    device: Device,
    queue: Queue,
    line: Interrupts,
    blocks: u64,
    current: Option<Operation>,
    /// Why the driver has to stop, if it has to.
    failed: Option<Problem>,
}

impl Disk {
    /// Moves an operation forward. The generated code calls the functions below again
    /// and again for a caller that waits, so this is asked several times about the
    /// same operation. Returns `None` as long as the device has not finished it.
    fn work_on(&mut self, wanted: Operation) -> Option<bool> {
        match &self.current {
            Some(current) if *current == wanted => {
                let worked = self.queue.finished()?;
                self.current = None;
                return Some(worked);
            }
            // The device is busy with the operation of another caller.
            Some(_) if self.queue.finished().is_none() => return None,
            // The caller of the last operation has not come back for it in time, or
            // has given up. This one takes its place.
            Some(_) | None => {}
        }
        self.queue.start(wanted.block, wanted.data.as_ref());
        if let Err(problem) = self.device.notify() {
            self.failed = Some(problem);
        }
        self.current = Some(wanted);
        None
    }
}

/// The requests of other programs. The code that receives them and calls these
/// functions is generated from the description of the interface.
impl Service for Disk {
    fn size(&mut self) -> SizeReply {
        SizeReply {
            blocks: self.blocks,
            block_size: BLOCK_SIZE as u32,
        }
    }

    fn read(&mut self, block: u64) -> Option<ReadReply> {
        let mut reply = ReadReply {
            done: false,
            data: [0; BLOCK_SIZE],
        };
        if block < self.blocks {
            reply.done = self.work_on(Operation { block, data: None })?;
        }
        if reply.done {
            reply.data = self.queue.data();
        }
        Some(reply)
    }

    fn write(&mut self, block: u64, data: [u8; BLOCK_SIZE]) -> Option<bool> {
        if block >= self.blocks {
            return Some(false);
        }
        let data = Some(data);
        self.work_on(Operation { block, data })
    }

    /// The only notifications are the interrupts of the device. Whoever waits for a
    /// block is asked again right after this.
    fn notified(&mut self, _bits: u64) {
        if let Err(error) = self.line.allow() {
            self.failed = Some(error.into());
        }
    }

    fn stopped(&self) -> bool {
        self.failed.is_some()
    }
}

fn main() {
    if let Err(problem) = run() {
        println!("disk: stopped, because {problem}");
        larix::exit(1);
    }
}

fn run() -> Result<(), Problem> {
    let channel = Channel::from(Handle::from_start(handle::CHANNEL));
    let line = Interrupts::from(Handle::from_start(handle::LINE));
    let bus = Channel::from(Handle::from_start(handle::BUS));
    let memory = Memory::from(Handle::from_start(handle::MEMORY));

    let mut device = Device::set_up(bus, handle::FIRST_AREA)?;
    let queue = Queue::new(&memory)?;
    line.bind(&channel, INTERRUPT)?;
    device.use_interrupt(&line)?;
    device.use_queue(queue::ENTRIES, queue.parts())?;

    let mut disk = Disk {
        blocks: device.blocks(),
        device,
        queue,
        line,
        current: None,
        failed: None,
    };
    println!("disk: {} blocks of {BLOCK_SIZE} bytes", disk.blocks);
    serve(&channel, &mut disk)?;
    Err(disk
        .failed
        .unwrap_or(Problem::Device("the driver has stopped")))
}
