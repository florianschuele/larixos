// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! A driver for the disks of virtual machines, which follow the virtio standard. Such
//! a disk is a PCI device.
//!
//! So far, the driver sets the device up and reports the size of the disk. It cannot
//! read or write blocks yet.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

mod device;

use device::{Device, Problem};
use interfaces::disk::{Service, SizeReply, serve};
use larix::{Channel, Handle, println};

larix::main!(main);

/// What the supervisor gives to the driver of a PCI device, in this order: its
/// interrupt line, its own channel, the bus driver, memory that the device can use,
/// and then the areas of registers that the device has.
mod handle {
    pub const CHANNEL: u64 = 2;
    pub const BUS: u64 = 3;
    pub const FIRST_AREA: u64 = 5;
}

const BLOCK_SIZE: u32 = 512;

struct Disk {
    blocks: u64,
}

/// The requests of other programs. The code that receives them and calls these
/// functions is generated from the description of the interface.
impl Service for Disk {
    fn size(&mut self) -> SizeReply {
        SizeReply {
            blocks: self.blocks,
            block_size: BLOCK_SIZE,
        }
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
    let bus = Channel::from(Handle::from_start(handle::BUS));
    let mut device = Device::set_up(bus, handle::FIRST_AREA)?;
    let mut disk = Disk {
        blocks: device.blocks(),
    };
    println!("disk: {} blocks of {BLOCK_SIZE} bytes", disk.blocks);
    serve(&channel, &mut disk)?;
    Ok(())
}
