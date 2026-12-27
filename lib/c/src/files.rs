// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Files, pipes, the current directory and the simplest output.

use core::ffi::{c_char, c_int, c_uint, c_void};

use unix::{Error, File};

use crate::errno::{EBADF, EINVAL, EMFILE, ERANGE, fail, number};
use crate::{state, text};

// The same values as in `include/fcntl.h`.
const O_WRONLY: c_int = 1;
const O_RDWR: c_int = 2;
const O_CREAT: c_int = 0o100;
const O_TRUNC: c_int = 0o1000;

/// Gives an open file the lowest free number.
fn keep(file: File) -> c_int {
    let kept = state::with(|state| {
        let place = state.files.iter().position(Option::is_none)?;
        state.files[place] = Some(file);
        Some(place as c_int)
    });
    kept.unwrap_or_else(|| fail(EMFILE))
}

/// Lets a function use the open file with a number.
fn with_file<T>(number: c_int, action: impl FnOnce(&mut File) -> T) -> Option<T> {
    state::with(|state| {
        let place = usize::try_from(number).ok()?;
        state.files.get_mut(place)?.as_mut().map(action)
    })
}

fn open_file(path: &str, flags: c_int) -> Result<File, Error> {
    let write = flags & (O_WRONLY | O_RDWR) != 0;
    let replace = flags & O_TRUNC != 0 && write;
    match unix::open(path, write) {
        Ok(file) if replace => {
            // The file service cannot make a file shorter. A new one takes its place.
            file.close()?;
            unix::remove(path)?;
            unix::create(path)
        }
        Err(Error::NotFound) if flags & O_CREAT != 0 => unix::create(path),
        result => result,
    }
}

/// Opens a file and returns its number, or -1.
///
/// # Safety
///
/// The path ends with a zero byte.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn open(path: *const c_char, flags: c_int, _mode: c_uint) -> c_int {
    // SAFETY: The caller promises a text that ends with a zero byte.
    let Some(path) = (unsafe { text(path) }) else {
        return fail(EINVAL);
    };
    match open_file(path, flags) {
        Ok(file) => keep(file),
        Err(error) => fail(number(error)),
    }
}

/// Reads up to `count` bytes. Returns how many there were, 0 at the end, or -1.
///
/// # Safety
///
/// The buffer has room for `count` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn read(file: c_int, buffer: *mut c_void, count: usize) -> isize {
    if buffer.is_null() {
        return fail(EINVAL) as isize;
    }
    // SAFETY: The caller promises that the buffer has room for this many bytes.
    let buffer = unsafe { core::slice::from_raw_parts_mut(buffer.cast::<u8>(), count) };
    match with_file(file, |file| file.read(buffer)) {
        Some(Ok(count)) => count as isize,
        Some(Err(error)) => fail(number(error)) as isize,
        None => fail(EBADF) as isize,
    }
}

/// Writes `count` bytes. Returns how many were written, or -1.
///
/// # Safety
///
/// The buffer holds `count` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn write(file: c_int, buffer: *const c_void, count: usize) -> isize {
    if buffer.is_null() {
        return fail(EINVAL) as isize;
    }
    // SAFETY: The caller promises that the buffer holds this many bytes.
    let bytes = unsafe { core::slice::from_raw_parts(buffer.cast::<u8>(), count) };
    match with_file(file, |file| file.write(bytes)) {
        Some(Ok(())) => count as isize,
        Some(Err(error)) => fail(number(error)) as isize,
        None => fail(EBADF) as isize,
    }
}

/// Gives up a number. A file that this program has opened is closed. The three
/// files from the start belong to the starter too, and stay open for it.
#[unsafe(no_mangle)]
pub extern "C" fn close(file: c_int) -> c_int {
    let taken = state::with(|state| {
        let place = usize::try_from(file).ok()?;
        state.files.get_mut(place)?.take().map(|file| (place, file))
    });
    match taken {
        Some((place, file)) if place > 2 => match file.close() {
            Ok(()) => 0,
            Err(error) => fail(number(error)),
        },
        Some(_) => 0,
        None => fail(EBADF),
    }
}

/// Creates a pipe. The first number is its end for reading, the second one its end
/// for writing.
///
/// # Safety
///
/// The pointer leads to room for two numbers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pipe(ends: *mut c_int) -> c_int {
    if ends.is_null() {
        return fail(EINVAL);
    }
    let (reading, writing) = match unix::pipe() {
        Ok(ends) => ends,
        Err(error) => return fail(number(error)),
    };
    let reading = keep(reading);
    let writing = keep(writing);
    if reading < 0 || writing < 0 {
        close(reading);
        close(writing);
        return fail(EMFILE);
    }
    // SAFETY: The caller promises room for two numbers.
    unsafe {
        ends.write(reading);
        ends.add(1).write(writing);
    }
    0
}

/// Calls a function of the library underneath with a path from C.
///
/// # Safety
///
/// The path ends with a zero byte.
unsafe fn with_path(path: *const c_char, action: fn(&str) -> Result<(), Error>) -> c_int {
    // SAFETY: The caller promises a text that ends with a zero byte.
    let Some(path) = (unsafe { text(path) }) else {
        return fail(EINVAL);
    };
    match action(path) {
        Ok(()) => 0,
        Err(error) => fail(number(error)),
    }
}

/// Removes a file.
///
/// # Safety
///
/// The path ends with a zero byte.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn unlink(path: *const c_char) -> c_int {
    // SAFETY: The caller of this function promises the same.
    unsafe { with_path(path, unix::remove) }
}

/// Creates an empty directory. The rights are ignored.
///
/// # Safety
///
/// The path ends with a zero byte.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mkdir(path: *const c_char, _mode: c_uint) -> c_int {
    // SAFETY: The caller of this function promises the same.
    unsafe { with_path(path, unix::create_directory) }
}

/// Removes a directory that is empty.
///
/// # Safety
///
/// The path ends with a zero byte.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rmdir(path: *const c_char) -> c_int {
    // SAFETY: The caller of this function promises the same.
    unsafe { with_path(path, unix::remove_directory) }
}

/// Gives a file or a directory another name. A file that has the new name already
/// is replaced.
///
/// # Safety
///
/// Both paths end with a zero byte.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rename(from: *const c_char, to: *const c_char) -> c_int {
    // SAFETY: The caller promises texts that end with a zero byte.
    let (Some(from), Some(to)) = (unsafe { text(from) }, unsafe { text(to) }) else {
        return fail(EINVAL);
    };
    // This fails if there is no such file, which is as good.
    let _ = unix::remove(to);
    match unix::rename(from, to) {
        Ok(()) => 0,
        Err(error) => fail(number(error)),
    }
}

/// Makes another directory the current one.
///
/// # Safety
///
/// The path ends with a zero byte.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chdir(path: *const c_char) -> c_int {
    // SAFETY: The caller promises a text that ends with a zero byte.
    let Some(path) = (unsafe { text(path) }) else {
        return fail(EINVAL);
    };
    match unix::change_directory(path) {
        Ok(()) => 0,
        Err(error) => fail(number(error)),
    }
}

/// Writes the current directory into the buffer, with a zero byte behind it. Returns
/// the buffer, or null if it is too small.
///
/// # Safety
///
/// The buffer has room for `size` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn getcwd(buffer: *mut c_char, size: usize) -> *mut c_char {
    let mut directory = [0; unix::LONGEST_PATH];
    let directory = unix::current_directory(&mut directory);
    if buffer.is_null() || size <= directory.len() {
        fail(ERANGE);
        return core::ptr::null_mut();
    }
    // SAFETY: The caller promises room for `size` bytes, which is more than the
    // text and the zero byte need.
    unsafe {
        core::ptr::copy_nonoverlapping(directory.as_ptr(), buffer.cast::<u8>(), directory.len());
        buffer.add(directory.len()).write(0);
    }
    buffer
}

fn write_output(bytes: &[u8]) -> c_int {
    match with_file(1, |file| file.write(bytes)) {
        Some(Ok(())) => 0,
        Some(Err(error)) => fail(number(error)),
        None => fail(EBADF),
    }
}

/// Writes a text and the end of a line to the output.
///
/// # Safety
///
/// The text ends with a zero byte.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn puts(line: *const c_char) -> c_int {
    if line.is_null() {
        return fail(EINVAL);
    }
    // SAFETY: The caller promises a text that ends with a zero byte.
    let bytes = unsafe { core::ffi::CStr::from_ptr(line) }.to_bytes();
    if write_output(bytes) < 0 || write_output(b"\n") < 0 {
        return -1;
    }
    0
}

/// Writes one character to the output. Returns it, or -1.
#[unsafe(no_mangle)]
pub extern "C" fn putchar(character: c_int) -> c_int {
    match write_output(&[character as u8]) {
        0 => character as u8 as c_int,
        _ => -1,
    }
}
