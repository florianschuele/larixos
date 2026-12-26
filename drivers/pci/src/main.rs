// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! The bus driver for PCI. It finds the devices on the PCI buses of the machine, and
//! reads and writes their settings for the supervisor and for their drivers.
//!
//! It reaches the settings through two ports: the first one selects a device and a
//! position, the second one gives access to the value there. This covers the first 256
//! bytes of the settings of each device.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use interfaces::pci::{DeviceReply, OwnDeviceReply, ReadReply, RegistersReply, Service, serve};
use larix::{Channel, Error, Handle, Ports, println};

larix::main!(main);

const SELECT_PORT: u16 = 0xcf8;
const DATA_PORT: u16 = 0xcfc;
const SELECT_ON: u32 = 1 << 31;

// Positions in the settings of a device.
const MAKER: u16 = 0x00;
const PRODUCT: u16 = 0x02;
const COMMAND: u16 = 0x04;
const VARIANT: u16 = 0x09;
const SUBCLASS: u16 = 0x0a;
const CLASS: u16 = 0x0b;
const KIND: u16 = 0x0e;
const FIRST_AREA: u16 = 0x10;
const NEXT_BUS: u16 = 0x19; // Only in a bridge.
const SETTINGS_SIZE: u16 = 256;

const NO_DEVICE: u16 = 0xffff;
const KIND_MASK: u8 = 0x7f;
const KIND_BRIDGE: u8 = 1; // Leads to another bus.
const SEVERAL_FUNCTIONS: u8 = 0x80;
const COMMAND_USE_MEMORY: u16 = 1 << 1;

// Bits in the description of an area of registers.
const AREA_USES_PORTS: u32 = 1 << 0;
const AREA_64_BITS: u32 = 0b100;
const AREA_KIND_MASK: u32 = 0b110;
const AREA_ADDRESS_MASK: u32 = !0xf;

const MOST_DEVICES: usize = 32;
const AREAS: usize = 6;
const BUSES: usize = 256;

/// Labels of handles tell who calls. 0 is the supervisor, which can do everything.
/// The label of a driver is the number of its device plus one. All others can only
/// look at the list.
const SUPERVISOR: u64 = 0;

#[derive(Clone, Copy)]
struct Device {
    bus: u8,
    slot: u8,
    function: u8,
    /// A bridge leads to another bus and has no areas of registers of its own kind.
    bridge: bool,
    /// Whether the areas were measured since this driver has started.
    measured: bool,
    /// Address and size of each area of registers. The size is 0 if there is none.
    areas: [(u64, u64); AREAS],
}

const NOTHING: Device = Device {
    bus: 0,
    slot: 0,
    function: 0,
    bridge: false,
    measured: false,
    areas: [(0, 0); AREAS],
};

struct Bus {
    ports: Ports,
    devices: [Device; MOST_DEVICES],
    count: usize,
    /// The label of the handle that the current caller has used.
    caller: u64,
    /// Why the driver has to stop, if it has to.
    failed: Option<Error>,
}

impl Bus {
    /// Selects a position in the settings of a device, and returns the port for it.
    fn select(&self, device: &Device, offset: u16) -> Result<u16, Error> {
        let place = u32::from(device.bus) << 16
            | u32::from(device.slot) << 11
            | u32::from(device.function) << 8
            | u32::from(offset & !3);
        self.ports.write_u32(SELECT_PORT, SELECT_ON | place)?;
        Ok(DATA_PORT + (offset & 3))
    }

    fn get(&self, device: &Device, offset: u16, size: u8) -> Result<u32, Error> {
        let port = self.select(device, offset)?;
        Ok(match size {
            1 => self.ports.read(port)?.into(),
            2 => self.ports.read_u16(port)?.into(),
            _ => self.ports.read_u32(port)?,
        })
    }

    fn set(&self, device: &Device, offset: u16, size: u8, value: u32) -> Result<(), Error> {
        let port = self.select(device, offset)?;
        match size {
            1 => self.ports.write(port, value as u8),
            2 => self.ports.write_u16(port, value as u16),
            _ => self.ports.write_u32(port, value),
        }
    }

    /// Finds out where the areas of registers of a device are, and how large. A device
    /// tells the size of an area when all ones are written to its address: the bits
    /// that stay 0 are the ones that an address cannot have.
    ///
    /// The device does not work while it is measured, and a request that its driver
    /// has handed to it in that moment can get lost. So this happens only when the
    /// supervisor or the driver of the device asks for the areas, which they do while
    /// the driver starts, and not for all devices when this driver starts: it can
    /// start again while the other drivers are working.
    fn measure_areas(&self, device: &mut Device) -> Result<(), Error> {
        // While the addresses are wrong, the device must not react to them.
        let command = self.get(device, COMMAND, 2)?;
        self.set(device, COMMAND, 2, command & !u32::from(COMMAND_USE_MEMORY))?;
        let mut area = 0;
        while area < AREAS {
            let offset = FIRST_AREA + 4 * area as u16;
            let low = self.get(device, offset, 4)?;
            let wide = low & AREA_USES_PORTS == 0 && low & AREA_KIND_MASK == AREA_64_BITS;
            let high_offset = offset + 4;
            let high = if wide && area + 1 < AREAS {
                self.get(device, high_offset, 4)?
            } else {
                0
            };

            self.set(device, offset, 4, u32::MAX)?;
            let mut mask = u64::from(self.get(device, offset, 4)? & AREA_ADDRESS_MASK);
            self.set(device, offset, 4, low)?;
            if wide {
                self.set(device, high_offset, 4, u32::MAX)?;
                mask |= u64::from(self.get(device, high_offset, 4)?) << 32;
                self.set(device, high_offset, 4, high)?;
            } else {
                mask |= u64::from(u32::MAX) << 32;
            }
            if low & AREA_USES_PORTS == 0 && mask != u64::from(u32::MAX) << 32 && mask != 0 {
                let address = u64::from(high) << 32 | u64::from(low & AREA_ADDRESS_MASK);
                device.areas[area] = (address, (!mask).wrapping_add(1));
            }
            area += if wide { 2 } else { 1 };
        }
        self.set(device, COMMAND, 2, command)
    }

    /// Looks at one function of a device. Returns the number of the bus behind it, if
    /// it is a bridge, and whether the device has several functions.
    fn look_at(&mut self, bus: u8, slot: u8, function: u8) -> Result<(Option<u8>, bool), Error> {
        let mut device = Device {
            bus,
            slot,
            function,
            ..NOTHING
        };
        if self.get(&device, MAKER, 2)? as u16 == NO_DEVICE {
            return Ok((None, false));
        }
        let kind = self.get(&device, KIND, 1)? as u8;
        let mut next_bus = None;
        if kind & KIND_MASK == KIND_BRIDGE {
            next_bus = Some(self.get(&device, NEXT_BUS, 1)? as u8);
            device.bridge = true;
        }
        if self.count < MOST_DEVICES {
            self.devices[self.count] = device;
            self.count += 1;
        }
        Ok((next_bus, kind & SEVERAL_FUNCTIONS != 0))
    }

    /// Goes through all buses that can be reached from the first one.
    fn find_devices(&mut self) -> Result<(), Error> {
        let mut to_visit = [false; BUSES];
        let mut visited = [false; BUSES];
        to_visit[0] = true;
        while let Some(bus) = (0..BUSES).find(|&bus| to_visit[bus] && !visited[bus]) {
            visited[bus] = true;
            for slot in 0..32 {
                let (next_bus, several) = self.look_at(bus as u8, slot, 0)?;
                let mut found = [next_bus; 8];
                if several {
                    for function in 1..8 {
                        found[function as usize] = self.look_at(bus as u8, slot, function)?.0;
                    }
                }
                for next in found.into_iter().flatten() {
                    to_visit[usize::from(next)] = true;
                }
            }
        }
        Ok(())
    }

    fn known(&self, index: u32) -> Option<&Device> {
        self.devices[..self.count].get(index as usize)
    }

    /// The device, if the caller may use its settings.
    fn usable(&self, index: u32) -> Option<Device> {
        let allowed = self.caller == SUPERVISOR || self.caller == u64::from(index) + 1;
        self.known(index).filter(|_| allowed).copied()
    }

    /// Remembers an error of the kernel, and turns it into "nothing".
    fn note<T>(&mut self, result: Result<T, Error>) -> Option<T> {
        result.map_err(|error| self.failed = Some(error)).ok()
    }
}

fn fits(offset: u16, size: u8) -> bool {
    matches!(size, 1 | 2 | 4)
        && offset.is_multiple_of(u16::from(size))
        && offset + u16::from(size) <= SETTINGS_SIZE
}

/// The requests of other programs. The code that receives them and calls these
/// functions is generated from the description of the interface.
impl Service for Bus {
    fn count(&mut self) -> u32 {
        self.count as u32
    }

    fn device(&mut self, index: u32) -> DeviceReply {
        let mut reply = DeviceReply {
            found: false,
            bus: 0,
            slot: 0,
            function: 0,
            maker: 0,
            product: 0,
            class: 0,
            subclass: 0,
            variant: 0,
        };
        let Some(device) = self.known(index).copied() else {
            return reply;
        };
        let values = [MAKER, PRODUCT].map(|offset| self.get(&device, offset, 2));
        let bytes = [CLASS, SUBCLASS, VARIANT].map(|offset| self.get(&device, offset, 1));
        let ([Ok(maker), Ok(product)], [Ok(class), Ok(subclass), Ok(variant)]) = (values, bytes)
        else {
            self.failed = Some(Error::Unknown);
            return reply;
        };
        reply = DeviceReply {
            found: true,
            bus: device.bus,
            slot: device.slot,
            function: device.function,
            maker: maker as u16,
            product: product as u16,
            class: class as u8,
            subclass: subclass as u8,
            variant: variant as u8,
        };
        reply
    }

    fn own_device(&mut self) -> OwnDeviceReply {
        let index = self.caller.wrapping_sub(1);
        OwnDeviceReply {
            found: index < self.count as u64,
            index: index as u32,
        }
    }

    fn registers(&mut self, index: u32, area: u8) -> RegistersReply {
        // Only who may use the device can cause the measuring. For all others, the
        // areas are known once it has happened.
        if let Some(mut device) = self.usable(index).filter(|d| !d.measured && !d.bridge) {
            let result = self.measure_areas(&mut device);
            if self.note(result).is_some() {
                device.measured = true;
                self.devices[index as usize] = device;
            }
        }
        let (address, size) = self
            .known(index)
            .and_then(|device| device.areas.get(usize::from(area)))
            .copied()
            .unwrap_or((0, 0));
        RegistersReply { address, size }
    }

    fn read(&mut self, index: u32, offset: u16, size: u8) -> ReadReply {
        let value = self
            .usable(index)
            .filter(|_| fits(offset, size))
            .and_then(|device| {
                let result = self.get(&device, offset, size);
                self.note(result)
            });
        ReadReply {
            allowed: value.is_some(),
            number: value.unwrap_or(0),
        }
    }

    fn write(&mut self, index: u32, offset: u16, size: u8, value: u32) -> bool {
        // A driver that moved the registers of its device could put them on top of
        // something else.
        let areas = FIRST_AREA..FIRST_AREA + 4 * AREAS as u16;
        let touches_areas = offset < areas.end && offset + u16::from(size) > areas.start;
        self.usable(index)
            .filter(|_| fits(offset, size) && !touches_areas)
            .and_then(|device| {
                let result = self.set(&device, offset, size, value);
                self.note(result)
            })
            .is_some()
    }

    fn caller(&mut self, label: u64) {
        self.caller = label;
    }

    fn stopped(&self) -> bool {
        self.failed.is_some()
    }
}

fn main() {
    if let Err(error) = run() {
        println!("pci: stopped, because {error}");
        larix::exit(1);
    }
}

fn run() -> Result<(), Error> {
    let mut bus = Bus {
        ports: Ports::from(Handle::from_start(1)),
        devices: [NOTHING; MOST_DEVICES],
        count: 0,
        caller: u64::MAX,
        failed: None,
    };
    let channel = Channel::from(Handle::from_start(2));
    bus.find_devices()?;
    println!("pci: found {} devices", bus.count);
    serve(&channel, &mut bus)?;
    Err(bus.failed.unwrap_or(Error::Unknown))
}
