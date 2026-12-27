// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Gives a file or a directory another name, or moves it into another directory.
//! The first argument is what moves. The second one is the new name, or a directory,
//! in which it keeps its name. A file that has the new name already is replaced.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use unix::{Error, LONGEST_PATH, eprintln};

larix::main!(main);

fn main() {
    let mut arguments = larix::arguments().skip(1);
    let (Some(from), Some(to), None) = (arguments.next(), arguments.next(), arguments.next())
    else {
        eprintln!("mv: give what moves and its new place");
        larix::exit(1);
    };
    // In a directory, it keeps its name.
    let mut inside = [0; LONGEST_PATH];
    let mut target = to;
    if let Ok(directory) = unix::list(to) {
        let _ = directory.close();
        let name = from
            .trim_end_matches('/')
            .rsplit('/')
            .next()
            .unwrap_or(from);
        let length = to.len() + 1 + name.len();
        if length > inside.len() {
            eprintln!("mv: {to}: {}", Error::LongPath);
            larix::exit(1);
        }
        inside[..to.len()].copy_from_slice(to.as_bytes());
        inside[to.len()] = b'/';
        inside[to.len() + 1..length].copy_from_slice(name.as_bytes());
        target = core::str::from_utf8(&inside[..length]).unwrap_or(to);
    }
    // A file with the new name goes. This fails for a directory and if there is
    // nothing, and then the next step says what is wrong.
    let _ = unix::remove(target);
    if let Err(error) = unix::rename(from, target) {
        eprintln!("mv: {from}: {error}");
        larix::exit(1);
    }
}
