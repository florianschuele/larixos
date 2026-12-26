// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! The current directory of the program: where paths begin that do not start with a
//! slash.
//!
//! It is only a text that this library keeps. The file service knows nothing of it,
//! and gets whole paths from the top directory.

use core::sync::atomic::{AtomicU8, AtomicUsize, Ordering};

use crate::Error;
use crate::file::list;

/// The longest path that the file service takes, in bytes.
pub const LONGEST_PATH: usize = 255;

/// The current directory, once the program has changed it. Before that, the length
/// is 0, and it is the directory in which the program has started.
static CURRENT: [AtomicU8; LONGEST_PATH] = [const { AtomicU8::new(0) }; LONGEST_PATH];
static LENGTH: AtomicUsize = AtomicUsize::new(0);

/// Copies the current directory into the buffer and returns it. It starts with a
/// slash and does not end with one, except for the top directory itself.
pub fn current_directory(buffer: &mut [u8; LONGEST_PATH]) -> &str {
    let length = LENGTH.load(Ordering::Relaxed);
    if length == 0 {
        return larix::start_directory();
    }
    for (byte, kept) in buffer.iter_mut().zip(&CURRENT[..length]) {
        *byte = kept.load(Ordering::Relaxed);
    }
    core::str::from_utf8(&buffer[..length]).unwrap_or("/")
}

/// Adds the parts of a path to the whole path in the buffer, which has this length.
/// "." stands for the same place, and ".." for the directory above.
fn walk(path: &str, buffer: &mut [u8; LONGEST_PATH], mut length: usize) -> Result<usize, Error> {
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                // Back to before the last slash. Above the top is the top.
                while length > 0 && buffer[length - 1] != b'/' {
                    length -= 1;
                }
                length = length.saturating_sub(1);
            }
            part => {
                let end = length + 1 + part.len();
                let room = buffer.get_mut(length..end).ok_or(Error::LongPath)?;
                room[0] = b'/';
                room[1..].copy_from_slice(part.as_bytes());
                length = end;
            }
        }
    }
    Ok(length)
}

/// Turns a path into a whole one from the top directory, without ".", ".." and
/// double slashes. A path that does not start with a slash begins in the current
/// directory.
pub(crate) fn resolve<'a>(
    path: &str,
    buffer: &'a mut [u8; LONGEST_PATH],
) -> Result<&'a str, Error> {
    let mut length = 0;
    if !path.starts_with('/') {
        let mut current = [0; LONGEST_PATH];
        length = walk(current_directory(&mut current), buffer, 0)?;
    }
    let length = walk(path, buffer, length)?;
    if length == 0 {
        return Ok("/");
    }
    core::str::from_utf8(&buffer[..length]).map_err(|_| Error::NotFound)
}

/// Makes another directory the current one. It has to exist.
pub fn change_directory(path: &str) -> Result<(), Error> {
    let mut whole = [0; LONGEST_PATH];
    let whole = resolve(path, &mut whole)?;
    list(whole)?.close()?;
    for (kept, byte) in CURRENT.iter().zip(whole.bytes()) {
        kept.store(byte, Ordering::Relaxed);
    }
    LENGTH.store(whole.len(), Ordering::Relaxed);
    Ok(())
}
