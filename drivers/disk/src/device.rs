// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Finds the registers of a virtio device and takes the first steps that the standard
//! asks for. This part is the same for all kinds of virtio devices.

use core::fmt;

use interfaces::pci::Client;
use larix::protocol::CallError;
use larix::{Channel, Error, Handle, Mapping, Memory};

// Positions in the settings of every PCI device.
const COMMAND: u16 = 0x04;
const STATUS: u16 = 0x06;
const FIRST_ENTRY: u16 = 0x34;
const COMMAND_USE_MEMORY: u32 = 1 << 1;
const COMMAND_USE_OTHER_MEMORY: u32 = 1 << 2; // Lets the device read and write memory.
const STATUS_HAS_ENTRIES: u32 = 1 << 4;

// The settings contain a list of entries. Each one starts with its kind and the
// position of the next one. A virtio device has one for each group of registers,
// which says in which area the group is, and where.
const ENTRY_VIRTIO: u32 = 0x09;
const MOST_ENTRIES: u32 = 48;
const GROUP_COMMON: u32 = 1;
const GROUP_DEVICE: u32 = 4;

// Registers that all virtio devices have, as positions in the common group.
const FEATURES_PART: usize = 0x00; // Selects one half of the 64 features.
const FEATURES: usize = 0x04;
const WANTED_PART: usize = 0x08;
const WANTED: usize = 0x0c;
const STATE: usize = 0x14;

// Steps of the set-up, which the driver reports in the state register.
const STATE_NOTICED: u8 = 1;
const STATE_HAS_DRIVER: u8 = 2;
const STATE_FEATURES_AGREED: u8 = 8;

/// The only feature that this driver needs: the device follows version 1 of the
/// standard. It is bit 32, so bit 0 of the upper half.
const VERSION_1: u32 = 1 << 0;

const AREAS: usize = 6;

/// Why the driver cannot go on.
#[derive(Debug)]
pub enum Problem {
    /// The kernel has refused something.
    Kernel(Error),
    /// A call to the bus driver or to another service has failed.
    Call(CallError),
    /// The device is not what the driver expects.
    Device(&'static str),
}

impl From<Error> for Problem {
    fn from(error: Error) -> Problem {
        Problem::Kernel(error)
    }
}

impl From<CallError> for Problem {
    fn from(error: CallError) -> Problem {
        Problem::Call(error)
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Problem::Kernel(error) => error.fmt(f),
            Problem::Call(error) => error.fmt(f),
            Problem::Device(text) => f.write_str(text),
        }
    }
}

/// Where a group of registers is.
#[derive(Clone, Copy)]
struct Group {
    area: usize,
    offset: usize,
}

/// A virtio device whose features are agreed.
pub struct Device {
    /// The areas of registers that the device has, mapped into this program.
    areas: [Option<Mapping>; AREAS],
    common: Group,
    specific: Group,
}

/// The settings of the device, which only the bus driver can reach.
struct Settings {
    bus: Client,
    index: u32,
}

impl Settings {
    fn read(&self, offset: u16, size: u8) -> Result<u32, Problem> {
        let reply = self.bus.read(self.index, offset, size)?;
        if !reply.allowed {
            return Err(Problem::Device("the bus driver does not show its settings"));
        }
        Ok(reply.number)
    }

    fn write(&self, offset: u16, size: u8, value: u32) -> Result<(), Problem> {
        if !self.bus.write(self.index, offset, size, value)? {
            return Err(Problem::Device(
                "the bus driver does not change its settings",
            ));
        }
        Ok(())
    }

    /// Goes through the list of entries and returns where a group of registers is.
    fn find_group(&self, wanted: u32) -> Result<Group, Problem> {
        if self.read(STATUS, 2)? & STATUS_HAS_ENTRIES == 0 {
            return Err(Problem::Device("it has no list of entries"));
        }
        let mut entry = self.read(FIRST_ENTRY, 1)? as u16 & !3;
        for _ in 0..MOST_ENTRIES {
            if entry == 0 {
                break;
            }
            let kind = self.read(entry, 1)?;
            let group = self.read(entry + 3, 1)?;
            if kind == ENTRY_VIRTIO && group == wanted {
                return Ok(Group {
                    area: self.read(entry + 4, 1)? as usize,
                    offset: self.read(entry + 8, 4)? as usize,
                });
            }
            entry = self.read(entry + 1, 1)? as u16 & !3;
        }
        Err(Problem::Device("a group of registers is missing"))
    }
}

impl Device {
    /// Finds the device, maps its registers and agrees on its features. The handles
    /// for the areas of registers start at the given number, in the order of the
    /// areas that the device has.
    pub fn set_up(bus: Channel, first_area: u64) -> Result<Device, Problem> {
        let bus = Client::new(bus);
        let own = bus.own_device()?;
        if !own.found {
            return Err(Problem::Device(
                "the bus driver knows no device for this driver",
            ));
        }
        let settings = Settings {
            bus,
            index: own.index,
        };

        let mut areas = [const { None }; AREAS];
        let mut next_handle = first_area;
        for (area, place) in areas.iter_mut().enumerate() {
            let size = settings.bus.registers(own.index, area as u8)?.size;
            if size != 0 {
                let memory = Memory::from(Handle::from_start(next_handle));
                next_handle += 1;
                *place = Some(memory.map_writable(size as usize)?);
            }
        }
        let command = settings.read(COMMAND, 2)?;
        settings.write(
            COMMAND,
            2,
            command | COMMAND_USE_MEMORY | COMMAND_USE_OTHER_MEMORY,
        )?;

        let mut device = Device {
            areas,
            common: settings.find_group(GROUP_COMMON)?,
            specific: settings.find_group(GROUP_DEVICE)?,
        };
        device.agree_on_features()?;
        Ok(device)
    }

    fn registers(&mut self, group: Group) -> Result<(&mut Mapping, usize), Problem> {
        let area = self.areas.get_mut(group.area).and_then(Option::as_mut);
        Ok((
            area.ok_or(Problem::Device(
                "a group of registers is in an area that is missing",
            ))?,
            group.offset,
        ))
    }

    /// The first steps of every virtio driver: start from a known state, tell the
    /// device that a driver is there, and agree on what both sides can do.
    fn agree_on_features(&mut self) -> Result<(), Problem> {
        let (common, at) = self.registers(self.common)?;
        common.set::<u8>(at + STATE, 0);
        common.set::<u8>(at + STATE, STATE_NOTICED);
        common.set::<u8>(at + STATE, STATE_NOTICED | STATE_HAS_DRIVER);

        common.set::<u32>(at + FEATURES_PART, 1);
        if common.get::<u32>(at + FEATURES) & VERSION_1 == 0 {
            return Err(Problem::Device("it follows an old version of the standard"));
        }
        common.set::<u32>(at + WANTED_PART, 0);
        common.set::<u32>(at + WANTED, 0);
        common.set::<u32>(at + WANTED_PART, 1);
        common.set::<u32>(at + WANTED, VERSION_1);

        let agreed = STATE_NOTICED | STATE_HAS_DRIVER | STATE_FEATURES_AGREED;
        common.set::<u8>(at + STATE, agreed);
        if common.get::<u8>(at + STATE) != agreed {
            return Err(Problem::Device(
                "it does not accept the features of this driver",
            ));
        }
        Ok(())
    }

    /// The size of the disk in blocks of 512 bytes. The registers that are special to
    /// a disk start with it.
    pub fn blocks(&mut self) -> u64 {
        let Ok((specific, at)) = self.registers(self.specific) else {
            return 0;
        };
        u64::from(specific.get::<u32>(at)) | u64::from(specific.get::<u32>(at + 4)) << 32
    }
}
