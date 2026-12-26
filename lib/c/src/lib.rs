// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! The C library of LarixOS (D13): the functions that programs in C expect, with
//! their usual names. This is a thin layer. The work is done by the library `unix`,
//! which programs in Rust use directly.
//!
//! The header files for C are in the folder `include`. They and this code have to
//! say the same about every function.
//!
//! A program in C gets raw pointers and plain numbers, so this code needs `unsafe`.
//! Every function trusts its caller as far as the C standard lets it: a pointer
//! leads to as many bytes as the caller says, and a text ends with a zero byte.

#![no_std]
// This library provides functions such as `strlen` itself. Without this line, the
// compiler can turn the loop inside such a function into a call of that function.
#![no_builtins]

mod errno;
mod files;
mod format;
mod processes;
mod start;
mod state;
mod text;

use core::ffi::{CStr, c_char};

/// The text behind a pointer from C, if it is valid text.
///
/// # Safety
///
/// The pointer is null or leads to bytes that end with a zero byte and stay as they
/// are while the result is in use.
unsafe fn text<'a>(pointer: *const c_char) -> Option<&'a str> {
    if pointer.is_null() {
        return None;
    }
    // SAFETY: The caller promises that the bytes end with a zero byte.
    unsafe { CStr::from_ptr(pointer) }.to_str().ok()
}
