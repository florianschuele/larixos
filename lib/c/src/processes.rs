// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Starting other programs, waiting for them, and the end of this one.
//!
//! The kernel has no `fork` (D8). A program starts another one with `posix_spawn`.

use core::ffi::{c_char, c_int, c_void};

use larix::End;

use crate::errno::{ECHILD, EINVAL, EMFILE, fail, number};
use crate::state::{self, MOST_CHILDREN};
use crate::text;

const MOST_ARGUMENTS: usize = 16;
/// The numbers of the signals that Unix would report for these ends.
const KILLED: c_int = 9;
const WRONG_ADDRESS: c_int = 11;

/// Ends the program with this result.
#[unsafe(no_mangle)]
pub extern "C" fn exit(result: c_int) -> ! {
    larix::exit(result as u8)
}

/// Ends the program with this result, at once.
#[unsafe(no_mangle)]
pub extern "C" fn _exit(result: c_int) -> ! {
    larix::exit(result as u8)
}

/// Starts the program in a file, with the same input, output and place for errors
/// as this one. Writes the number of the new program to `child`. Returns 0, or the
/// number of an error. The two settings and the environment are not supported and
/// have to be null.
///
/// # Safety
///
/// The path ends with a zero byte. The arguments are a list of such texts that ends
/// with null. `child` is null or leads to room for a number.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn posix_spawn(
    child: *mut c_int,
    path: *const c_char,
    actions: *const c_void,
    attributes: *const c_void,
    arguments: *const *const c_char,
    _environment: *const *const c_char,
) -> c_int {
    // SAFETY: The caller promises a text that ends with a zero byte.
    let Some(path) = (unsafe { text(path) }) else {
        return EINVAL;
    };
    if !actions.is_null() || !attributes.is_null() || arguments.is_null() {
        return EINVAL;
    }
    let mut words = [""; MOST_ARGUMENTS];
    let mut count = 0;
    loop {
        // SAFETY: The caller promises a list that ends with null, and the loop
        // stops there.
        let word = unsafe { arguments.add(count).read() };
        if word.is_null() {
            break;
        }
        // SAFETY: Every entry of the list is a text that ends with a zero byte.
        match unsafe { text(word) } {
            Some(word) if count < MOST_ARGUMENTS => words[count] = word,
            _ => return EINVAL,
        }
        count += 1;
    }

    let started = state::with(|state| {
        let place = state.children.iter().position(Option::is_none);
        let Some(place) = place else {
            return Err(EMFILE);
        };
        let [Some(input), Some(output), Some(errors), ..] = &state.files else {
            return Err(EINVAL);
        };
        let process = unix::start(path, &words[..count], input, output, errors).map_err(number)?;
        state.children[place] = Some(process);
        Ok(place as c_int + 1)
    });
    match started {
        Ok(number) => {
            if !child.is_null() {
                // SAFETY: The caller promises room for a number.
                unsafe { child.write(number) };
            }
            0
        }
        Err(error) => error,
    }
}

/// Waits until a program that this one has started has ended. With -1, it waits for
/// the one with the lowest number. Writes how the program has ended to `status`,
/// for the macros of `sys/wait.h`. Returns the number of the program, or -1.
///
/// # Safety
///
/// `status` is null or leads to room for a number.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn waitpid(child: c_int, status: *mut c_int, _options: c_int) -> c_int {
    let taken = state::with(|state| {
        let place = match child {
            -1 => state.children.iter().position(Option::is_some)?,
            child => usize::try_from(child).ok()?.checked_sub(1)?,
        };
        let process = state.children.get_mut(place)?.take()?;
        Some((place, process))
    });
    let Some((place, process)) = taken else {
        return fail(ECHILD);
    };
    debug_assert!(place < MOST_CHILDREN);
    let end = match process.wait() {
        Ok(end) => end,
        Err(_) => return fail(ECHILD),
    };
    if !status.is_null() {
        let value = match end {
            End::Exit(result) => c_int::from(result) << 8,
            End::Forced => KILLED,
            End::Crash => WRONG_ADDRESS,
        };
        // SAFETY: The caller promises room for a number.
        unsafe { status.write(value) };
    }
    place as c_int + 1
}
