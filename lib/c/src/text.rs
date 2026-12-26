// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Functions for texts that end with a zero byte. Those for plain memory, such as
//! `memcpy`, come with the Rust compiler.

use core::ffi::{CStr, c_char, c_int};

/// The length of a text, without its zero byte.
///
/// # Safety
///
/// The text ends with a zero byte.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn strlen(text: *const c_char) -> usize {
    // The functions of Rust for such texts call this one, so it counts by itself.
    let mut length = 0;
    // SAFETY: The caller promises a text that ends with a zero byte, and the loop
    // stops there.
    while unsafe { text.add(length).read() } != 0 {
        length += 1;
    }
    length
}

/// Compares two texts. Returns 0 if they are the same, a negative number if the
/// first one comes first in the order of their bytes, and a positive one otherwise.
///
/// # Safety
///
/// Both texts end with a zero byte.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn strcmp(first: *const c_char, second: *const c_char) -> c_int {
    // SAFETY: The caller promises texts that end with a zero byte.
    let (first, second) = unsafe { (CStr::from_ptr(first), CStr::from_ptr(second)) };
    match first.to_bytes().cmp(second.to_bytes()) {
        core::cmp::Ordering::Less => -1,
        core::cmp::Ordering::Equal => 0,
        core::cmp::Ordering::Greater => 1,
    }
}
