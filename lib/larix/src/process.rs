// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

use core::fmt;

use crate::interface::{self, MEMORY_EXECUTE, MEMORY_READ, MEMORY_WRITE};
use crate::interface::{PROCESS_CRASHED, PROCESS_ENDED};
use crate::{Channel, Error, Handle, Memory, Rights};

/// What a process can do with memory. Writing and running code at once is not possible.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    /// Only read.
    Read,
    /// Read and write.
    Write,
    /// Read, and run as code.
    Execute,
}

/// How a process has ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// By itself, with this result.
    Exit(u8),
    /// It did something forbidden.
    Crash,
    /// Another process has ended it.
    Forced,
}

impl fmt::Display for End {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            End::Exit(result) => write!(f, "has ended with the result {result}"),
            End::Crash => f.write_str("has crashed"),
            End::Forced => f.write_str("was ended"),
        }
    }
}

/// Another process. A new one is empty: it gets its memory and its handles from the
/// program that creates it, and runs only when that program starts it.
#[derive(Debug)]
pub struct Process(Handle);

impl Process {
    /// Creates an empty process. The name appears in reports about crashes.
    pub fn create(name: &str) -> Result<Process, Error> {
        interface::create_process(name.as_bytes()).map(|number| Process(Handle::from_start(number)))
    }

    /// The handle, for example to make a copy.
    pub fn handle(&self) -> &Handle {
        &self.0
    }

    /// Makes memory accessible in the process, at an address that is the start of a
    /// page. The memory stays alive as long as it is mapped somewhere.
    pub fn map(&self, memory: &Memory, address: u64, access: Access) -> Result<(), Error> {
        let access = match access {
            Access::Read => MEMORY_READ,
            Access::Write => MEMORY_WRITE,
            Access::Execute => MEMORY_EXECUTE,
        };
        interface::map_into(self.0.number(), memory.handle().number(), address, access)
    }

    /// Gives the process a handle, with the same or fewer rights. Returns the number
    /// under which the process finds it.
    pub fn give(&self, handle: &Handle, rights: Rights) -> Result<u64, Error> {
        interface::give(self.0.number(), handle.number(), rights.0, 0)
    }

    /// The same for a handle of a channel in which this program can receive. The
    /// service gets the label with every call that uses the new handle, so it knows
    /// who calls. The label cannot be 0.
    pub fn give_labelled(
        &self,
        channel: &Channel,
        rights: Rights,
        label: u64,
    ) -> Result<u64, Error> {
        interface::give(self.0.number(), channel.handle().number(), rights.0, label)
    }

    /// Sets how urgent the process is, before it starts: from 1 to 31, where a higher
    /// number runs first. It cannot be more urgent than this program. Without this,
    /// the process is as urgent as this program.
    pub fn set_priority(&self, priority: u8) -> Result<(), Error> {
        interface::set_priority(self.0.number(), priority.into())
    }

    /// Lets the process run, from this address on and with this stack. Its first code
    /// finds the argument in the first register for arguments. Possible only once.
    pub fn start(&self, address: u64, stack: u64, argument: u64) -> Result<(), Error> {
        interface::start(self.0.number(), address, stack, argument)
    }

    /// Waits until the process has ended.
    pub fn wait(&self) -> Result<End, Error> {
        match interface::wait(self.0.number())? {
            PROCESS_CRASHED => Ok(End::Crash),
            PROCESS_ENDED => Ok(End::Forced),
            result => u8::try_from(result)
                .map(End::Exit)
                .map_err(|_| Error::Unknown),
        }
    }

    /// Ends the process, whatever it is doing. [`wait`](Process::wait) returns when
    /// nothing is left of it.
    pub fn end(&self) -> Result<(), Error> {
        interface::end(self.0.number())
    }

    /// Asks for a notification with these bits when the process ends, or at once if it
    /// has. Only the last request for a process counts.
    pub fn watch(&self, channel: &Channel, bits: u64) -> Result<(), Error> {
        interface::watch(self.0.number(), channel.handle().number(), bits)
    }
}

/// Turns it back into a plain handle, to pass it on.
impl From<Process> for Handle {
    fn from(object: Process) -> Handle {
        object.0
    }
}

impl From<Handle> for Process {
    fn from(handle: Handle) -> Process {
        Process(handle)
    }
}
