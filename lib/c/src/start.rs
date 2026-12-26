// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! What happens before the function `main` of a program in C.

use core::cell::UnsafeCell;
use core::ffi::{c_char, c_int};

const MOST_ARGUMENTS: usize = 32;

/// The list of arguments for `main`. It ends with null.
struct List(UnsafeCell<[*const c_char; MOST_ARGUMENTS + 1]>);

// SAFETY: A program has one thread, and the list is written once before `main`.
unsafe impl Sync for List {}

static ARGUMENTS: List = List(UnsafeCell::new([core::ptr::null(); MOST_ARGUMENTS + 1]));

unsafe extern "C" {
    /// The function that every program in C provides.
    fn main(count: c_int, arguments: *const *const c_char) -> c_int;
}

/// The library `larix` calls this as the main function of the program. It hands the
/// arguments to `main` and ends the program with the result of `main`.
#[unsafe(no_mangle)]
fn larix_main() {
    // SAFETY: This runs once, before anything else uses the list.
    let list = unsafe { &mut *ARGUMENTS.0.get() };
    let mut count = 0;
    // Every argument has a zero byte behind it in the page that the starter has
    // filled, so it is a text for C as it is.
    for (place, argument) in list.iter_mut().zip(larix::arguments().take(MOST_ARGUMENTS)) {
        *place = argument.as_ptr().cast();
        count += 1;
    }
    // SAFETY: The program provides `main` with this type. The list ends with null
    // and stays as it is from here on.
    let result = unsafe { main(count, list.as_ptr()) };
    larix::exit(result as u8);
}
