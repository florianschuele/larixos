// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Removes files.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use unix::eprintln;

larix::main!(main);

fn main() {
    let mut failed = false;
    let mut paths = larix::arguments().skip(1).peekable();
    if paths.peek().is_none() {
        eprintln!("rm: the name of a file is missing");
        failed = true;
    }
    for path in paths {
        if let Err(error) = unix::remove(path) {
            eprintln!("rm: {path}: {error}");
            failed = true;
        }
    }
    larix::exit(failed.into());
}
