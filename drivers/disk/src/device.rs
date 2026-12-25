// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Finds the registers of a virtio device and takes the first steps that the standard
//! asks for. This part is the same for all kinds of virtio devices.

use core::fmt;

use interfaces::pci::Client;
use larix::protocol::CallError;
use larix::{Channel, Error, Handle, Interrupts, Mapping, Memory};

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
const ENTRY_MESSAGES: u32 = 0x11; // For interrupts that the device sends as messages.
const MOST_ENTRIES: u32 = 48;
const GROUP_COMMON: u32 = 1;
const GROUP_NOTIFY: u32 = 2;
const GROUP_DEVICE: u32 = 4;

// Registers that all virtio devices have, as positions in the common group.
const FEATURES_PART: usize = 0x00; // Selects one half of the 64 features.
const FEATURES: usize = 0x04;
const WANTED_PART: usize = 0x08;
const WANTED: usize = 0x0c;
const CHANGE_MESSAGE: usize = 0x10; // Which interrupt reports changed settings.
const STATE: usize = 0x14;
const QUEUE_NUMBER: usize = 0x16; // Selects the queue that the next ones are about.
const QUEUE_SIZE: usize = 0x18;
const QUEUE_MESSAGE: usize = 0x1a; // Which interrupt reports finished requests.
const QUEUE_ON: usize = 0x1c;
const QUEUE_NOTIFY_PLACE: usize = 0x1e;
const QUEUE_DESCRIPTIONS: usize = 0x20; // Physical addresses of the three parts.
const QUEUE_FROM_DRIVER: usize = 0x28;
const QUEUE_FROM_DEVICE: usize = 0x30;

const NO_MESSAGE: u16 = 0xffff;
const MESSAGES_ON: u32 = 1 << 15;

// Steps of the set-up, which the driver reports in the state register.
const STATE_NOTICED: u8 = 1;
const STATE_HAS_DRIVER: u8 = 2;
const STATE_FEATURES_AGREED: u8 = 8;
const STATE_READY: u8 = 4;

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
    settings: Settings,
    /// The areas of registers that the device has, mapped into this program.
    areas: [Option<Mapping>; AREAS],
    common: Group,
    specific: Group,
    /// Where the driver writes to tell the device that a queue has new requests.
    notify: Group,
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

    /// Goes through the list of entries and returns the position of one. For a
    /// virtio entry, the group of registers has to match as well.
    fn find_entry(&self, wanted: u32, group: Option<u32>) -> Result<u16, Problem> {
        if self.read(STATUS, 2)? & STATUS_HAS_ENTRIES == 0 {
            return Err(Problem::Device("it has no list of entries"));
        }
        let mut entry = self.read(FIRST_ENTRY, 1)? as u16 & !3;
        for _ in 0..MOST_ENTRIES {
            if entry == 0 {
                break;
            }
            let kind = self.read(entry, 1)?;
            if kind == wanted && (group.is_none() || Some(self.read(entry + 3, 1)?) == group) {
                return Ok(entry);
            }
            entry = self.read(entry + 1, 1)? as u16 & !3;
        }
        Err(Problem::Device("an entry in its settings is missing"))
    }

    /// Returns where a group of registers is.
    fn find_group(&self, wanted: u32) -> Result<Group, Problem> {
        let entry = self.find_entry(ENTRY_VIRTIO, Some(wanted))?;
        Ok(Group {
            area: self.read(entry + 4, 1)? as usize,
            offset: self.read(entry + 8, 4)? as usize,
        })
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
            notify: settings.find_group(GROUP_NOTIFY)?,
            settings,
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

    /// Tells the device to interrupt by sending the message of this line. A device
    /// has a table of messages, and this fills in the first one.
    pub fn use_interrupt(&mut self, line: &Interrupts) -> Result<(), Problem> {
        let (address, value) = line.message()?;
        let entry = self.settings.find_entry(ENTRY_MESSAGES, None)?;
        let table = self.settings.read(entry + 4, 4)?;
        let place = Group {
            area: (table & 7) as usize,
            offset: (table & !7) as usize,
        };
        let (messages, at) = self.registers(place)?;
        messages.set::<u32>(at, address as u32);
        messages.set::<u32>(at + 4, (address >> 32) as u32);
        messages.set::<u32>(at + 8, value.into());
        messages.set::<u32>(at + 12, 0); // Not blocked.
        let control = self.settings.read(entry + 2, 2)?;
        self.settings.write(entry + 2, 2, control | MESSAGES_ON)?;

        let (common, at) = self.registers(self.common)?;
        common.set::<u16>(at + CHANGE_MESSAGE, NO_MESSAGE);
        Ok(())
    }

    /// Tells the device where its first queue is and how many requests fit, and that
    /// the driver is ready. The three addresses are physical ones.
    pub fn use_queue(&mut self, entries: u16, parts: [u64; 3]) -> Result<(), Problem> {
        let multiplier = {
            let entry = self.settings.find_entry(ENTRY_VIRTIO, Some(GROUP_NOTIFY))?;
            self.settings.read(entry + 16, 4)? as usize
        };
        let (common, at) = self.registers(self.common)?;
        common.set::<u16>(at + QUEUE_NUMBER, 0);
        if common.get::<u16>(at + QUEUE_SIZE) < entries {
            return Err(Problem::Device("its queue is too small"));
        }
        common.set::<u16>(at + QUEUE_SIZE, entries);
        common.set::<u16>(at + QUEUE_MESSAGE, 0);
        if common.get::<u16>(at + QUEUE_MESSAGE) != 0 {
            return Err(Problem::Device("it cannot interrupt for its queue"));
        }
        let places = [QUEUE_DESCRIPTIONS, QUEUE_FROM_DRIVER, QUEUE_FROM_DEVICE];
        for (place, address) in places.into_iter().zip(parts) {
            common.set::<u32>(at + place, address as u32);
            common.set::<u32>(at + place + 4, (address >> 32) as u32);
        }
        let notify_place = usize::from(common.get::<u16>(at + QUEUE_NOTIFY_PLACE));
        common.set::<u16>(at + QUEUE_ON, 1);
        let ready = common.get::<u8>(at + STATE) | STATE_READY;
        common.set::<u8>(at + STATE, ready);
        self.notify.offset += notify_place * multiplier;
        Ok(())
    }

    /// Tells the device that its first queue has a new request.
    pub fn notify(&mut self) -> Result<(), Problem> {
        let (notify, at) = self.registers(self.notify)?;
        notify.set::<u16>(at, 0);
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
