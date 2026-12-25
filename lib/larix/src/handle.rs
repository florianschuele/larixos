// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

use core::ops::BitOr;

use crate::{Error, interface};

/// The right to use an object of the kernel. The program gives it back automatically as
/// soon as the handle goes out of scope.
#[derive(Debug, PartialEq, Eq)]
pub struct Handle(u64);

impl Handle {
    /// A handle that the program has got from the one that started it. Both have to
    /// agree on the number.
    pub fn from_start(number: u64) -> Handle {
        Handle(number)
    }

    /// A second handle for the same object, with the same or fewer rights. Only possible if
    /// this one may be given to others.
    pub fn copy(&self, rights: Rights) -> Result<Handle, Error> {
        interface::give_to_self(self.0, rights.0).map(Handle)
    }

    pub(crate) fn number(&self) -> u64 {
        self.0
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        interface::close(self.0);
    }
}

/// What a handle allows. Several rights are combined with `|`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rights(pub(crate) u64);

impl Rights {
    /// Read memory.
    pub const READ: Rights = Rights(1 << 0);
    /// Write to memory.
    pub const WRITE: Rights = Rights(1 << 1);
    /// Run code in memory.
    pub const EXECUTE: Rights = Rights(1 << 2);
    /// Prepare, start and end a process, and wait for its end.
    pub const CONTROL: Rights = Rights(1 << 3);
    /// Give the handle to other processes.
    pub const GIVE: Rights = Rights(1 << 4);
    /// Call a service through a channel.
    pub const CALL: Rights = Rights(1 << 5);
    /// Send notifications through a channel.
    pub const NOTIFY: Rights = Rights(1 << 6);
    /// Receive from a channel, as a service does.
    pub const RECEIVE: Rights = Rights(1 << 7);
    /// Learn where memory is, to tell a device.
    pub const ADDRESS: Rights = Rights(1 << 8);
}

impl Rights {
    /// The rights for these bits, as the kernel numbers them. For generated code.
    pub const fn from_bits(bits: u64) -> Rights {
        Rights(bits)
    }
}

impl BitOr for Rights {
    type Output = Rights;

    fn bitor(self, other: Rights) -> Rights {
        Rights(self.0 | other.0)
    }
}
