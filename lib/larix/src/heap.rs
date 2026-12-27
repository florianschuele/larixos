// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Memory that grows while a program runs. With it, a program can use the types of
//! Rust that need it, such as `Vec`, `String` and `Box`, after the line
//! `extern crate alloc;`.
//!
//! The program asks the kernel for memory in large pieces and hands out small ones.
//! What is given back is kept in a list, in the order of its addresses, and pieces
//! that touch each other become one again. No piece has a header: who gives memory
//! back says how large it is.

use core::ptr::{self, NonNull};

/// Every piece is a multiple of this size and starts at a multiple of it.
const UNIT: usize = 16;

/// A piece of memory that is free. It starts with its own size and the address of
/// the next one.
#[repr(C)]
struct Free {
    size: usize,
    next: *mut Free,
}
const _: () = assert!(size_of::<Free>() == UNIT);

/// The pieces of memory that are free, in the order of their addresses.
pub(crate) struct FreeList {
    first: *mut Free,
}

fn round_up(value: usize, unit: usize) -> usize {
    value.div_ceil(unit) * unit
}

impl FreeList {
    pub(crate) const fn new() -> FreeList {
        FreeList {
            first: ptr::null_mut(),
        }
    }

    /// Takes a piece out of the list. The size is rounded up to a multiple of the
    /// unit. Returns `None` if no free piece is large enough.
    pub(crate) fn take(&mut self, size: usize) -> Option<NonNull<u8>> {
        let size = round_up(size.max(1), UNIT);
        let mut link: *mut *mut Free = &raw mut self.first;
        // SAFETY: Every pointer in the list leads to a free piece, which starts with
        // a valid `Free` and belongs to nobody else.
        unsafe {
            while let Some(piece) = NonNull::new(*link) {
                let piece = piece.as_ptr();
                if (*piece).size >= size {
                    let rest = (*piece).size - size;
                    if rest == 0 {
                        *link = (*piece).next;
                    } else {
                        // The piece is cut. Its end stays in the list.
                        let end = piece.byte_add(size);
                        end.write(Free {
                            size: rest,
                            next: (*piece).next,
                        });
                        *link = end;
                    }
                    return NonNull::new(piece.cast());
                }
                link = &raw mut (*piece).next;
            }
        }
        None
    }

    /// Puts a piece into the list, and joins it with the free pieces that touch it.
    ///
    /// # Safety
    ///
    /// The piece is memory that nothing else uses and that stays valid, it starts at
    /// a multiple of the unit, and its size is the one with which it was taken or
    /// with which it came from the system.
    pub(crate) unsafe fn give(&mut self, start: *mut u8, size: usize) {
        let size = round_up(size.max(1), UNIT);
        let piece: *mut Free = start.cast();
        let mut link: *mut *mut Free = &raw mut self.first;
        let mut before: *mut Free = ptr::null_mut();
        // SAFETY: As in `take`. The caller guarantees that the new piece is free
        // memory of this size.
        unsafe {
            while !(*link).is_null() && *link < piece {
                before = *link;
                link = &raw mut (*before).next;
            }
            let after = *link;
            piece.write(Free { size, next: after });
            *link = piece;
            if !after.is_null() && piece.byte_add(size) == after {
                (*piece).size += (*after).size;
                (*piece).next = (*after).next;
            }
            if !before.is_null() && before.byte_add((*before).size) == piece {
                (*before).size += (*piece).size;
                (*before).next = (*piece).next;
            }
        }
    }

    /// Takes a piece that starts at a multiple of `align`, which is a power of two.
    pub(crate) fn take_aligned(&mut self, size: usize, align: usize) -> Option<NonNull<u8>> {
        let size = round_up(size.max(1), UNIT);
        if align <= UNIT {
            return self.take(size);
        }
        // A piece that is larger by `align` contains one that starts at the right
        // place. What lies in front of it and behind it goes back.
        let whole = self.take(size + align)?.as_ptr();
        let skipped = whole.align_offset(align);
        // SAFETY: Both parts are inside the piece that was just taken, and are not
        // used by the piece that is handed out.
        unsafe {
            if skipped != 0 {
                self.give(whole, skipped);
            }
            let start = whole.byte_add(skipped);
            if align != skipped {
                self.give(start.byte_add(size), align - skipped);
            }
            NonNull::new(start)
        }
    }
}

/// The part that only exists on LarixOS: memory from the kernel, and the place where
/// Rust finds all of this.
#[cfg(target_os = "none")]
mod system {
    use core::alloc::{GlobalAlloc, Layout};
    use core::cell::UnsafeCell;
    use core::ptr;
    use core::sync::atomic::{AtomicUsize, Ordering};

    use super::{FreeList, UNIT, round_up};
    use crate::interface::{self, MEMORY_WRITE};
    use crate::memory::next_address;

    /// The program asks the kernel for at least this much at a time, and the kernel
    /// gives at most the second size in one piece.
    const SMALLEST_REQUEST: usize = 256 * 1024;
    const LARGEST_REQUEST: usize = 16 * 1024 * 1024;
    const PAGE_SIZE: usize = 4096;

    /// How many bytes the program has got from the kernel for this.
    static FROM_KERNEL: AtomicUsize = AtomicUsize::new(0);

    struct Heap(UnsafeCell<FreeList>);

    // SAFETY: A program has one thread, so nothing uses the list at the same time.
    unsafe impl Sync for Heap {}

    #[global_allocator]
    static HEAP: Heap = Heap(UnsafeCell::new(FreeList::new()));

    /// Asks the kernel for more memory and puts it into the list.
    fn grow(list: &mut FreeList, least: usize) -> bool {
        let size = round_up(least, PAGE_SIZE).max(SMALLEST_REQUEST);
        if size > LARGEST_REQUEST {
            return false;
        }
        let Ok(memory) = interface::create_memory(size as u64) else {
            return false;
        };
        let address = next_address(size);
        // SAFETY: Nothing else in the program uses addresses in this area, and this
        // one is new.
        let mapped = unsafe { interface::map(memory, address, MEMORY_WRITE) };
        // The mapping keeps the memory. The handle is not needed any more.
        interface::close(memory);
        if mapped.is_err() {
            return false;
        }
        FROM_KERNEL.fetch_add(size, Ordering::Relaxed);
        // SAFETY: The kernel has just mapped this memory for this program alone, at
        // the start of a page, and it stays until the program ends.
        unsafe { list.give(address as *mut u8, size) };
        true
    }

    // SAFETY: Every piece that is handed out is in memory of this program that
    // nothing else uses, has at least the wanted size, and starts at a multiple of
    // the wanted alignment.
    unsafe impl GlobalAlloc for Heap {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            // SAFETY: A program has one thread, and nothing here calls this again.
            let list = unsafe { &mut *self.0.get() };
            let (size, align) = (layout.size(), layout.align());
            if let Some(piece) = list.take_aligned(size, align) {
                return piece.as_ptr();
            }
            // With a large alignment, the piece is cut out of a larger one.
            let needed = if align > UNIT { size + align } else { size };
            if !grow(list, needed + UNIT) {
                return ptr::null_mut();
            }
            list.take_aligned(size, align)
                .map_or(ptr::null_mut(), |piece| piece.as_ptr())
        }

        unsafe fn dealloc(&self, piece: *mut u8, layout: Layout) {
            // SAFETY: As in `alloc`. Rust guarantees that the piece came from there
            // with this layout, so it has this size and belongs to nobody else.
            unsafe { (*self.0.get()).give(piece, layout.size()) };
        }
    }

    /// How many bytes this program has got from the kernel for memory that grows.
    /// What the program has given back is still among them, to be used again.
    pub fn heap_size() -> usize {
        FROM_KERNEL.load(Ordering::Relaxed)
    }
}

#[cfg(target_os = "none")]
pub use system::heap_size;

/// The list of free pieces, on memory of a normal program.
#[cfg(test)]
mod tests {
    use super::*;

    /// A list with one free piece of this many bytes. The memory is never freed.
    fn list(size: usize) -> (FreeList, usize) {
        let memory = vec![0_u128; size / 16].leak();
        let start = memory.as_mut_ptr().cast::<u8>();
        let mut list = FreeList::new();
        // SAFETY: The memory belongs to nobody else and stays valid.
        unsafe { list.give(start, size) };
        (list, start as usize)
    }

    fn address(piece: Option<NonNull<u8>>) -> usize {
        piece.map_or(0, |piece| piece.as_ptr() as usize)
    }

    #[test]
    fn pieces_follow_each_other() {
        let (mut list, start) = list(160);
        assert_eq!(address(list.take(16)), start);
        assert_eq!(address(list.take(1)), start + 16, "sizes are rounded up");
        assert_eq!(address(list.take(100)), start + 32);
        assert_eq!(address(list.take(32)), 0, "only 16 bytes are left");
        assert_eq!(address(list.take(16)), start + 144);
        assert_eq!(address(list.take(1)), 0);
    }

    #[test]
    fn what_is_given_back_is_used_again() {
        let (mut list, start) = list(96);
        let pieces = [list.take(32), list.take(32), list.take(32)].map(address);
        assert_eq!(pieces, [start, start + 32, start + 64]);
        // SAFETY: These pieces were taken above with these sizes.
        unsafe {
            list.give(pieces[1] as *mut u8, 32);
            assert_eq!(address(list.take(48)), 0, "the free piece is too small");
            // The neighbours join it, in both orders.
            list.give(pieces[2] as *mut u8, 32);
            assert_eq!(address(list.take(64)), start + 32);
            list.give((start + 32) as *mut u8, 64);
            list.give(pieces[0] as *mut u8, 32);
        }
        assert_eq!(
            address(list.take(96)),
            start,
            "everything is one piece again"
        );
    }

    #[test]
    fn aligned_pieces() {
        let (mut list, start) = list(1024);
        list.take(16);
        let piece = address(list.take_aligned(64, 256));
        assert_eq!(piece % 256, 0);
        assert!(piece > start && piece + 64 <= start + 1024);
        // SAFETY: The piece was taken above with this size.
        unsafe { list.give(piece as *mut u8, 64) };
        // What was cut off in front of it and behind it is back in the list.
        assert_eq!(address(list.take(1008)), start + 16);
    }
}
