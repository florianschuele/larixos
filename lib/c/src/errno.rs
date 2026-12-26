// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Why the last function has failed, as a number. The numbers are those of
//! `include/errno.h`.

use core::ffi::c_int;
use core::sync::atomic::{AtomicI32, Ordering};

pub const ENOENT: c_int = 2;
pub const EIO: c_int = 5;
pub const EBADF: c_int = 9;
pub const ECHILD: c_int = 10;
pub const ENOEXEC: c_int = 8;
pub const ENOTDIR: c_int = 20;
pub const EISDIR: c_int = 21;
pub const EINVAL: c_int = 22;
pub const EMFILE: c_int = 24;
pub const ERANGE: c_int = 34;
pub const ENAMETOOLONG: c_int = 36;

static ERRNO: AtomicI32 = AtomicI32::new(0);

/// Returns where the number is. The header file turns `errno` into a use of this.
#[unsafe(no_mangle)]
pub extern "C" fn __errno_location() -> *mut c_int {
    ERRNO.as_ptr()
}

/// The number for an error of the library underneath.
pub fn number(error: unix::Error) -> c_int {
    match error {
        unix::Error::NotFound => ENOENT,
        unix::Error::LongPath => ENAMETOOLONG,
        unix::Error::IsDirectory => EISDIR,
        unix::Error::NotDirectory => ENOTDIR,
        unix::Error::Program(_) => ENOEXEC,
        unix::Error::Refused | unix::Error::Service(_) => EIO,
    }
}

/// Takes note of an error. Returns -1, which most functions return then.
pub fn fail(number: c_int) -> c_int {
    ERRNO.store(number, Ordering::Relaxed);
    -1
}
