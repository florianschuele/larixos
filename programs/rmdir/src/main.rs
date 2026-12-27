// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Removes directories that are empty.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use unix::eprintln;

larix::main!(main);

fn main() {
    let mut failed = false;
    let mut paths = larix::arguments().skip(1).peekable();
    if paths.peek().is_none() {
        eprintln!("rmdir: the name of a directory is missing");
        failed = true;
    }
    for path in paths {
        if let Err(error) = unix::remove_directory(path) {
            eprintln!("rmdir: {path}: {error}");
            failed = true;
        }
    }
    larix::exit(failed.into());
}
