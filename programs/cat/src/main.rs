// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Writes the content of files to its output, one after the other. Without a file,
//! it copies its input.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use unix::{Error, File, eprintln};

larix::main!(main);

/// Copies everything that is left of one file to another one.
fn copy(from: &mut File, to: &mut File) -> Result<(), Error> {
    let mut piece = [0; 1000];
    loop {
        let count = from.read(&mut piece)?;
        if count == 0 {
            return Ok(());
        }
        to.write(&piece[..count])?;
    }
}

fn show(path: &str, output: &mut File) -> Result<(), Error> {
    let mut file = unix::open(path, false)?;
    let copied = copy(&mut file, output);
    file.close()?;
    copied
}

fn main() {
    let mut output = unix::output();
    let mut failed = false;
    let mut paths = larix::arguments().skip(1).peekable();
    if paths.peek().is_none() {
        failed = copy(&mut unix::input(), &mut output).is_err();
    }
    for path in paths {
        if let Err(error) = show(path, &mut output) {
            eprintln!("cat: {path}: {error}");
            failed = true;
        }
    }
    larix::exit(failed.into());
}
