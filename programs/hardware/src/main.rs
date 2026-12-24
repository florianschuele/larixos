// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Lists the devices that the bus driver for PCI has found.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use interfaces::pci::Client;
use larix::protocol::CallError;
use larix::{Channel, Handle, println};

larix::main!(main);

const AREAS: u8 = 6;

fn main() {
    if let Err(error) = list() {
        println!("hardware: stopped, because {error}");
        larix::exit(1);
    }
}

fn list() -> Result<(), CallError> {
    let pci = Client::new(Channel::from(Handle::from_start(1)));
    for index in 0..pci.count()? {
        let device = pci.device(index)?;
        if !device.found {
            continue;
        }
        println!(
            "hardware: device {index} at {:02x}:{:02x}.{}: {:04x}:{:04x}, class {:02x}.{:02x}.{:02x}",
            device.bus,
            device.slot,
            device.function,
            device.maker,
            device.product,
            device.class,
            device.subclass,
            device.variant
        );
        for area in 0..AREAS {
            let registers = pci.registers(index, area)?;
            if registers.size != 0 {
                println!(
                    "hardware:   registers {area} at {:x}, {} bytes",
                    registers.address, registers.size
                );
            }
        }
    }
    // Other programs than the supervisor and the driver of a device must not be able
    // to read or change its settings.
    if pci.read(0, 0, 2)?.allowed || pci.write(0, 4, 2, 0)? {
        println!("hardware: WRONG RESULT: the settings of a device are open to everyone");
    }
    println!("hardware: end of the list");
    Ok(())
}
