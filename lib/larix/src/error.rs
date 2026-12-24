// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

use core::fmt;

/// Why the kernel has refused something.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// The kernel does not know this system call.
    UnknownCall,
    /// The process has no access to the memory there, or it is already in use.
    BadAddress,
    /// A value is too large or impossible for another reason.
    BadArgument,
    /// The handle does not exist, or is for another kind of object.
    BadHandle,
    /// The handle does not allow this.
    NoRight,
    /// There is not enough memory.
    NoMemory,
    /// The process has no room for another handle.
    TableFull,
    /// The process has already started, or not yet.
    WrongState,
    /// The time limit is over.
    TimeOver,
    /// Nobody can receive or answer any more.
    ServiceGone,
    /// Nobody waits for this reply.
    CallerGone,
    /// An error that this library does not know.
    Unknown,
}

impl Error {
    pub(crate) fn from_number(number: i64) -> Error {
        match number {
            -1 => Error::UnknownCall,
            -2 => Error::BadAddress,
            -3 => Error::BadArgument,
            -4 => Error::BadHandle,
            -5 => Error::NoRight,
            -6 => Error::NoMemory,
            -7 => Error::TableFull,
            -8 => Error::WrongState,
            -9 => Error::TimeOver,
            -10 => Error::ServiceGone,
            -11 => Error::CallerGone,
            _ => Error::Unknown,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            Error::UnknownCall => "unknown system call",
            Error::BadAddress => "no access to this address",
            Error::BadArgument => "impossible value",
            Error::BadHandle => "unknown handle",
            Error::NoRight => "not allowed",
            Error::NoMemory => "not enough memory",
            Error::TableFull => "too many handles",
            Error::WrongState => "wrong state of the process",
            Error::TimeOver => "the time is over",
            Error::ServiceGone => "the service is gone",
            Error::CallerGone => "the caller is gone",
            Error::Unknown => "unknown error",
        })
    }
}
