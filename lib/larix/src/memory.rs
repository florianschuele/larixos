// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

use core::sync::atomic::{AtomicU64, Ordering};

use crate::interface::{self, MEMORY_READ, MEMORY_WRITE};
use crate::{Error, Handle};

const PAGE_SIZE: u64 = 4096;

/// Where the next mapping goes. Every address is used only once, so two mappings can
/// never overlap. There is enough room for 64 TiB.
static NEXT_ADDRESS: AtomicU64 = AtomicU64::new(0x1000_0000_0000);

/// An address in this area for a new mapping of this size, which nothing else uses.
/// One page behind it stays free.
pub(crate) fn next_address(size: usize) -> u64 {
    let room = (size as u64).next_multiple_of(PAGE_SIZE) + PAGE_SIZE;
    NEXT_ADDRESS.fetch_add(room, Ordering::Relaxed)
}

/// Memory that can be shared with other processes.
#[derive(Debug)]
pub struct Memory(Handle);

impl Memory {
    /// Creates memory that contains only zeros.
    pub fn create(size: usize) -> Result<Memory, Error> {
        interface::create_memory(size as u64).map(|number| Memory(Handle::from_start(number)))
    }

    /// The handle, for example to make a copy.
    pub fn handle(&self) -> &Handle {
        &self.0
    }

    /// Where the memory is physically. A driver tells this to its device. Only
    /// possible for memory that was created for a device.
    pub fn address(&self) -> Result<u64, Error> {
        interface::memory_address(self.0.number())
    }

    /// Makes the first bytes of the memory accessible, only for reading.
    pub fn map(&self, size: usize) -> Result<Mapping, Error> {
        Mapping::new(self, size, MEMORY_READ)
    }

    /// Makes the first bytes of the memory accessible, also for writing.
    pub fn map_writable(&self, size: usize) -> Result<Mapping, Error> {
        Mapping::new(self, size, MEMORY_WRITE)
    }
}

/// Turns it back into a plain handle, to pass it on.
impl From<Memory> for Handle {
    fn from(object: Memory) -> Handle {
        object.0
    }
}

impl From<Handle> for Memory {
    fn from(handle: Handle) -> Memory {
        Memory(handle)
    }
}

/// Memory at an address of this program. It disappears as soon as this value goes out of
/// scope.
///
/// Another process can change shared memory at any time. So there are no references into
/// it, only functions that copy single values. If the memory is smaller than expected,
/// using the missing part ends the program, like every other wrong address.
#[derive(Debug)]
pub struct Mapping {
    address: u64,
    size: usize,
    writable: bool,
}

impl Mapping {
    fn new(memory: &Memory, size: usize, access: u64) -> Result<Mapping, Error> {
        // One page between two mappings stays free.
        let address = next_address(size);
        // SAFETY: Nothing else in the program uses addresses in this area, and this one
        // is new.
        unsafe { interface::map(memory.0.number(), address, access) }?;
        Ok(Mapping {
            address,
            size,
            writable: access == MEMORY_WRITE,
        })
    }

    /// The address of a number, after checking that it is inside.
    fn place(&self, index: usize) -> *mut u32 {
        assert!(
            index < self.size / size_of::<u32>(),
            "outside of the memory"
        );
        (self.address as usize + index * size_of::<u32>()) as *mut u32
    }

    /// Reads the number at this position, counted in numbers of 32 bits.
    pub fn read(&self, index: usize) -> u32 {
        // SAFETY: The address is inside the mapping and a multiple of four.
        unsafe { self.place(index).read_volatile() }
    }

    /// Writes a number to this position.
    pub fn write(&mut self, index: usize, value: u32) {
        assert!(self.writable, "the memory is only for reading");
        // SAFETY: As for read().
        unsafe { self.place(index).write_volatile(value) }
    }

    /// The address of a value at a position in bytes, after checking that it is
    /// inside and that the position suits the kind of value.
    fn value<T>(&self, offset: usize) -> *mut T {
        assert!(
            offset.is_multiple_of(size_of::<T>()),
            "a value at this position would not be aligned"
        );
        self.bytes(offset, size_of::<T>()).cast()
    }

    /// Reads a value at a position in bytes, with a single access of exactly its
    /// size. The registers of devices need that.
    pub fn get<T: Register>(&self, offset: usize) -> T {
        // SAFETY: The address is inside the mapping and aligned, and every content
        // is a valid number.
        unsafe { self.value::<T>(offset).read_volatile() }
    }

    /// Writes a value at a position in bytes, with a single access.
    pub fn set<T: Register>(&mut self, offset: usize, value: T) {
        assert!(self.writable, "the memory is only for reading");
        // SAFETY: As for get().
        unsafe { self.value::<T>(offset).write_volatile(value) }
    }

    /// The address of some bytes, after checking that all of them are inside.
    fn bytes(&self, offset: usize, length: usize) -> *mut u8 {
        let end = offset.checked_add(length);
        assert!(
            end.is_some_and(|end| end <= self.size),
            "outside of the memory"
        );
        (self.address as usize + offset) as *mut u8
    }

    /// Copies bytes out of the memory, starting at this position.
    pub fn read_bytes(&self, offset: usize, bytes: &mut [u8]) {
        let from = self.bytes(offset, bytes.len());
        for (i, byte) in bytes.iter_mut().enumerate() {
            // SAFETY: All of these addresses are inside the mapping.
            *byte = unsafe { from.add(i).read_volatile() };
        }
    }

    /// Copies bytes into the memory, starting at this position.
    pub fn write_bytes(&mut self, offset: usize, bytes: &[u8]) {
        assert!(self.writable, "the memory is only for reading");
        let to = self.bytes(offset, bytes.len());
        for (i, byte) in bytes.iter().enumerate() {
            // SAFETY: All of these addresses are inside the mapping.
            unsafe { to.add(i).write_volatile(*byte) };
        }
    }

    /// Copies bytes from another mapping into this one.
    pub fn copy_from(
        &mut self,
        offset: usize,
        source: &Mapping,
        source_offset: usize,
        length: usize,
    ) {
        assert!(self.writable, "the memory is only for reading");
        let from = source.bytes(source_offset, length);
        let to = self.bytes(offset, length);
        for i in 0..length {
            // SAFETY: All of these addresses are inside the two mappings.
            unsafe { to.add(i).write_volatile(from.add(i).read_volatile()) };
        }
    }
}

/// The kinds of numbers that a register of a device can hold.
pub trait Register: Copy + sealed::Sealed {}
impl Register for u8 {}
impl Register for u16 {}
impl Register for u32 {}
impl Register for u64 {}

/// Keeps programs from adding kinds of their own, which could have contents that
/// are not valid.
mod sealed {
    pub trait Sealed {}
    impl Sealed for u8 {}
    impl Sealed for u16 {}
    impl Sealed for u32 {}
    impl Sealed for u64 {}
}

impl Drop for Mapping {
    fn drop(&mut self) {
        // SAFETY: There are no references into the mapping, and it ends here.
        unsafe { interface::unmap(self.address) }
    }
}
