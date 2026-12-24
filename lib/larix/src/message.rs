// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

use crate::interface::{LARGEST_MESSAGE, MOST_PASSED_HANDLES, PassedHandle, RawMessage};
use crate::{Error, Handle, Rights};

const NOTHING: PassedHandle = PassedHandle {
    number: 0,
    rights: 0,
    label: 0,
};

/// Handles on their way to another process. They stay open until they have been sent.
pub(crate) type Attached = [Option<(Handle, Rights)>; MOST_PASSED_HANDLES];

/// Data and handles on their way to another process, or from there. The same message can
/// be used again and again.
#[derive(Debug)]
pub struct Message {
    pub(crate) raw: RawMessage,
    attached: Attached,
    received: [Option<Handle>; MOST_PASSED_HANDLES],
}

impl Message {
    /// An empty message.
    pub const fn new() -> Message {
        Message {
            raw: RawMessage {
                label: 0,
                caller: 0,
                bits: 0,
                size: 0,
                handle_count: 0,
                handles: [NOTHING; MOST_PASSED_HANDLES],
                data: [0; LARGEST_MESSAGE],
            },
            attached: [const { None }; MOST_PASSED_HANDLES],
            received: [const { None }; MOST_PASSED_HANDLES],
        }
    }

    /// The data.
    pub fn data(&self) -> &[u8] {
        // The kernel never writes a larger size, but slicing would notice it.
        &self.raw.data[..self.raw.size as usize]
    }

    /// The data, to change it in place.
    pub fn data_mut(&mut self) -> &mut [u8] {
        &mut self.raw.data[..self.raw.size as usize]
    }

    /// Replaces the data.
    pub fn set_data(&mut self, data: &[u8]) -> Result<(), Error> {
        let place = self
            .raw
            .data
            .get_mut(..data.len())
            .ok_or(Error::BadArgument)?;
        place.copy_from_slice(data);
        self.raw.size = data.len() as u64;
        Ok(())
    }

    /// The label that the service has given to the handle of the caller.
    pub fn label(&self) -> u64 {
        self.raw.label
    }

    /// Takes the next handle out of a received message. Handles that nobody takes are
    /// closed before the message is used again.
    pub fn take_handle(&mut self) -> Option<Handle> {
        self.received.iter_mut().find_map(Option::take)
    }

    /// Passes a handle on with the next sending. The message owns it from now on. To keep
    /// one as well, pass on a [copy](Handle::copy).
    pub fn attach(&mut self, handle: Handle, rights: Rights) -> Result<(), Error> {
        let free = self.attached.iter_mut().find(|place| place.is_none());
        *free.ok_or(Error::BadArgument)? = Some((handle, rights));
        Ok(())
    }

    /// Writes the attached handles into the part that the kernel reads. The caller of this
    /// function has to keep them until the kernel has read the message.
    pub(crate) fn prepare(&mut self) -> Attached {
        self.received = Default::default();
        let attached = core::mem::take(&mut self.attached);
        self.raw.handle_count = 0;
        for ((handle, rights), place) in attached.iter().flatten().zip(&mut self.raw.handles) {
            *place = PassedHandle {
                number: handle.number(),
                rights: rights.0,
                label: 0,
            };
            self.raw.handle_count += 1;
        }
        attached
    }

    /// Takes over the handles that the kernel has written into the message.
    pub(crate) fn accept(&mut self) {
        let count = self.raw.handle_count as usize;
        for (place, passed) in self.received.iter_mut().zip(&self.raw.handles).take(count) {
            *place = Some(Handle::from_start(passed.number));
        }
    }
}

impl Default for Message {
    fn default() -> Message {
        Message::new()
    }
}
