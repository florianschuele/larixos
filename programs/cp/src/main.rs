// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Copies a file. The first argument is the file, the second one the place for the
//! copy: a new name, or a directory, in which the copy gets the name of the file. A
//! file that is there already is replaced.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use unix::{Error, File, LONGEST_PATH, eprintln};

larix::main!(main);

/// Copies everything that is left of one file to another one.
fn copy_content(from: &mut File, to: &mut File) -> Result<(), Error> {
    let mut piece = [0; 1000];
    loop {
        let count = from.read(&mut piece)?;
        if count == 0 {
            return Ok(());
        }
        to.write(&piece[..count])?;
    }
}

fn copy(from: &str, to: &str) -> Result<(), Error> {
    let mut source = unix::open(from, false)?;
    // This fails if there is no such file yet, which is as good.
    let _ = unix::remove(to);
    let result = unix::create(to).and_then(|mut target| {
        let copied = copy_content(&mut source, &mut target);
        target.close().and(copied)
    });
    source.close().and(result)
}

fn main() {
    let mut arguments = larix::arguments().skip(1);
    let (Some(from), Some(to), None) = (arguments.next(), arguments.next(), arguments.next())
    else {
        eprintln!("cp: give a file and the place for its copy");
        larix::exit(1);
    };
    // In a directory, the copy gets the name of the file.
    let mut inside = [0; LONGEST_PATH];
    let mut target = to;
    if let Ok(directory) = unix::list(to) {
        let _ = directory.close();
        let name = from.rsplit('/').next().unwrap_or(from);
        let length = to.len() + 1 + name.len();
        if length > inside.len() {
            eprintln!("cp: {to}: {}", Error::LongPath);
            larix::exit(1);
        }
        inside[..to.len()].copy_from_slice(to.as_bytes());
        inside[to.len()] = b'/';
        inside[to.len() + 1..length].copy_from_slice(name.as_bytes());
        target = core::str::from_utf8(&inside[..length]).unwrap_or(to);
    }
    if let Err(error) = copy(from, target) {
        eprintln!("cp: {from}: {error}");
        larix::exit(1);
    }
}
