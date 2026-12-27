// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Access to devices for drivers. A driver can use only the ports and the interrupt
//! line that it was given.

use crate::interface::{self, HANDLE_ALL_INTERRUPTS, HANDLE_ALL_PORTS, HANDLE_DEVICE_MEMORY};
use crate::{Channel, Error, Handle, Memory};

/// Some ports of devices in a row.
#[derive(Debug)]
pub struct Ports(Handle);

impl Ports {
    /// All ports. Only the first program of the system has them, and it can ask for
    /// them once.
    pub fn all() -> Ports {
        Ports(Handle::from_start(HANDLE_ALL_PORTS))
    }

    /// The handle, for example to give it to a driver.
    pub fn handle(&self) -> &Handle {
        &self.0
    }

    /// A part of these ports, with the same rights.
    pub fn part(&self, first: u16, count: u16) -> Result<Ports, Error> {
        interface::ports_part(self.0.number(), first.into(), count.into())
            .map(|number| Ports(Handle::from_start(number)))
    }

    /// Reads a number of four bytes from a port.
    pub fn read_u32(&self, port: u16) -> Result<u32, Error> {
        interface::port_read(self.0.number(), port.into(), 4).map(|value| value as u32)
    }

    /// Switches the machine off. Only the handle for all ports allows that. Returns
    /// only if it did not work.
    pub fn power_off(&self) -> Error {
        match interface::power_off(self.0.number()) {
            Err(error) => error,
            Ok(()) => Error::Unknown,
        }
    }

    /// Tells about the running process with the lowest number that is higher than
    /// this one, or returns `None` if there is none. A list of all processes starts
    /// with 0. Only the handle for all ports allows that.
    pub fn process_after(&self, number: u64) -> Result<Option<ProcessInfo>, Error> {
        let mut raw = interface::RawProcessInfo::default();
        if !interface::process_info(self.0.number(), number, &mut raw)? {
            return Ok(None);
        }
        Ok(Some(ProcessInfo {
            number: raw.number,
            priority: raw.priority as u8,
            memory: raw.memory,
            time: core::time::Duration::from_nanos(raw.time),
            name: raw.name,
        }))
    }

    /// Ends the process with a number. Only the handle for all ports allows that.
    pub fn end_process(&self, number: u64) -> Result<(), Error> {
        interface::process_end_number(self.0.number(), number)
    }

    /// Writes a number of four bytes to a port.
    pub fn write_u32(&self, port: u16, value: u32) -> Result<(), Error> {
        interface::port_write(self.0.number(), port.into(), 4, value.into())
    }

    /// Reads a number of two bytes from a port.
    pub fn read_u16(&self, port: u16) -> Result<u16, Error> {
        interface::port_read(self.0.number(), port.into(), 2).map(|value| value as u16)
    }

    /// Writes a number of two bytes to a port.
    pub fn write_u16(&self, port: u16, value: u16) -> Result<(), Error> {
        interface::port_write(self.0.number(), port.into(), 2, value.into())
    }

    /// Reads a byte from a port.
    pub fn read(&self, port: u16) -> Result<u8, Error> {
        // A value of one byte always fits.
        interface::port_read(self.0.number(), port.into(), 1).map(|value| value as u8)
    }

    /// Writes a byte to a port.
    pub fn write(&self, port: u16, value: u8) -> Result<(), Error> {
        interface::port_write(self.0.number(), port.into(), 1, value.into())
    }
}

impl From<Handle> for Ports {
    fn from(handle: Handle) -> Ports {
        Ports(handle)
    }
}

/// One or more interrupt lines of devices.
#[derive(Debug)]
pub struct Interrupts(Handle);

impl Interrupts {
    /// All lines. Only the first program of the system has them, and it can ask for
    /// them once.
    pub fn all() -> Interrupts {
        Interrupts(Handle::from_start(HANDLE_ALL_INTERRUPTS))
    }

    /// The handle, for example to give it to a driver.
    pub fn handle(&self) -> &Handle {
        &self.0
    }

    /// A single line out of these, with the same rights.
    pub fn line(&self, line: u8) -> Result<Interrupts, Error> {
        interface::interrupt_part(self.0.number(), line.into())
            .map(|number| Interrupts(Handle::from_start(number)))
    }

    /// From now on, each interrupt of the line sends these bits into the channel as a
    /// notification. Only possible for a single line. After each interrupt, the line
    /// is blocked until [`allow`](Interrupts::allow).
    pub fn bind(&self, channel: &Channel, bits: u64) -> Result<(), Error> {
        interface::interrupt_bind(self.0.number(), channel.handle().number(), bits)
    }

    /// Allows the interrupts of the line again. A driver does this first and asks its
    /// device afterwards what has happened. Otherwise it can miss an interrupt.
    pub fn allow(&self) -> Result<(), Error> {
        interface::interrupt_allow(self.0.number())
    }
}

impl Interrupts {
    /// What a device has to send to interrupt on this line: the address to send to,
    /// and the value. Only for a single line that is not a wire. The driver writes
    /// both into its device.
    pub fn message(&self) -> Result<(u64, u16), Error> {
        let message = interface::interrupt_message(self.0.number())?;
        Ok((message >> 16, message as u16))
    }
}

/// Stands for all memory of devices. Only the first program of the system has it.
#[derive(Debug)]
pub struct DeviceMemory(Handle);

impl DeviceMemory {
    /// Only the first program can ask for it, and only once.
    pub fn all() -> DeviceMemory {
        DeviceMemory(Handle::from_start(HANDLE_DEVICE_MEMORY))
    }

    /// Memory for the registers of one device, at these physical addresses.
    pub fn registers(&self, address: u64, size: u64) -> Result<Memory, Error> {
        interface::device_memory(self.0.number(), address, size)
            .map(|number| Memory::from(Handle::from_start(number)))
    }

    /// Takes the screen from the kernel, for a driver. Returns its memory and how the
    /// pixels are laid out in it. The kernel draws nothing on the screen from then
    /// on, except for the report about its own crash.
    pub fn take_screen(&self) -> Result<(Memory, ScreenLayout), Error> {
        let mut raw = interface::RawScreenInfo::default();
        let handle = interface::screen_take(self.0.number(), &mut raw)?;
        let layout = ScreenLayout {
            width: raw.width as u32,
            height: raw.height as u32,
            stride: raw.stride as u32,
            red_shift: raw.red_shift as u8,
            green_shift: raw.green_shift as u8,
            blue_shift: raw.blue_shift as u8,
        };
        Ok((Memory::from(Handle::from_start(handle)), layout))
    }

    /// Memory that a device can read and write by itself. Its driver can ask where
    /// it is.
    pub fn buffer(&self, size: usize) -> Result<Memory, Error> {
        interface::device_buffer(self.0.number(), size as u64)
            .map(|number| Memory::from(Handle::from_start(number)))
    }
}

impl From<Handle> for Interrupts {
    fn from(handle: Handle) -> Interrupts {
        Interrupts(handle)
    }
}

/// What the kernel knows about a running process.
#[derive(Clone, Copy, Debug)]
pub struct ProcessInfo {
    /// Every process gets its own number, in the order of their creation.
    pub number: u64,
    /// How urgent it is, from 1 to 31.
    pub priority: u8,
    /// How many bytes of memory are mapped into it.
    pub memory: u64,
    /// For how long it has used the CPU.
    pub time: core::time::Duration,
    name: [u8; 32],
}

impl ProcessInfo {
    /// The name that the process got when it was created.
    pub fn name(&self) -> &str {
        let length = self.name.iter().position(|&byte| byte == 0);
        core::str::from_utf8(&self.name[..length.unwrap_or(self.name.len())]).unwrap_or("?")
    }
}

/// How the pixels of a screen are laid out in its memory. Each pixel has 32 bits, and
/// the lines follow each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScreenLayout {
    /// Visible pixels in a line.
    pub width: u32,
    /// Lines.
    pub height: u32,
    /// Pixels from the start of one line to the start of the next.
    pub stride: u32,
    /// Where the 8 bits of each colour are in a pixel.
    pub red_shift: u8,
    /// See `red_shift`.
    pub green_shift: u8,
    /// See `red_shift`.
    pub blue_shift: u8,
}

impl ScreenLayout {
    /// How many bytes the memory of the screen has.
    pub fn size(&self) -> usize {
        self.stride as usize * self.height as usize * 4
    }
}
