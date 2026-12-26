// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! The texts that a program has got from the one that started it: the directory in
//! which it starts, and its arguments.
//!
//! They are in one page at a fixed address, in this order, each one with a zero byte
//! behind it. The kernel hands the number of their bytes to the first code of the
//! program. Without such texts, the number is 0 and there is no page.

use core::sync::atomic::{AtomicUsize, Ordering};

/// Above the end of the stack, with room in between.
pub(crate) const ARGUMENTS_ADDRESS: u64 = 0x7fff_ff10_0000;
pub(crate) const ARGUMENTS_SIZE: usize = 4096;

/// How many bytes the arguments have. Set once, before the main function.
static LENGTH: AtomicUsize = AtomicUsize::new(0);

/// Takes note of what the kernel has handed to the first code of the program.
#[cfg(target_os = "none")]
pub(crate) fn set_length(length: u64) {
    let length = usize::try_from(length).map_or(ARGUMENTS_SIZE, |n| n.min(ARGUMENTS_SIZE));
    LENGTH.store(length, Ordering::Relaxed);
}

/// Goes through the arguments of the program, see [`arguments`].
#[derive(Clone, Debug)]
pub struct Arguments {
    rest: &'static [u8],
}

/// The arguments of the program, in their order. By convention, the first one is the
/// name of the program itself.
pub fn arguments() -> Arguments {
    let mut texts = texts();
    texts.next();
    texts
}

/// The directory in which the program starts. Paths that do not start with a slash
/// begin there. It is the top directory for a program that was told nothing.
pub fn start_directory() -> &'static str {
    texts()
        .next()
        .filter(|text| !text.is_empty())
        .unwrap_or("/")
}

/// All texts in the page: the directory, and then the arguments.
fn texts() -> Arguments {
    let length = LENGTH.load(Ordering::Relaxed);
    if length == 0 {
        return Arguments { rest: &[] };
    }
    // SAFETY: The length is not 0, so the program that started this one has mapped
    // the page at this address, for reading, before the start. It keeps no way to
    // change the page afterwards, and the page stays until the program ends. The
    // length is not larger than the page. If the starter has lied about the page,
    // this program ends with a wrong address.
    let rest = unsafe { core::slice::from_raw_parts(ARGUMENTS_ADDRESS as *const u8, length) };
    Arguments { rest }
}

impl Iterator for Arguments {
    type Item = &'static str;

    fn next(&mut self) -> Option<&'static str> {
        if self.rest.is_empty() {
            return None;
        }
        let end = self.rest.iter().position(|&byte| byte == 0);
        let (argument, rest) = match end {
            Some(end) => (&self.rest[..end], &self.rest[end + 1..]),
            None => (self.rest, &[][..]),
        };
        self.rest = rest;
        Some(core::str::from_utf8(argument).unwrap_or("?"))
    }
}
