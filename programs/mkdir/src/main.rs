// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Creates directories.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use unix::eprintln;

larix::main!(main);

fn main() {
    let mut failed = false;
    let mut paths = larix::arguments().skip(1).peekable();
    if paths.peek().is_none() {
        eprintln!("mkdir: the name of a directory is missing");
        failed = true;
    }
    for path in paths {
        if let Err(error) = unix::create_directory(path) {
            eprintln!("mkdir: {path}: {error}");
            failed = true;
        }
    }
    larix::exit(failed.into());
}
