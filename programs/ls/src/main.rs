// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Lists the names in directories, one in each line. Without a directory, it lists
//! the current one. For a file, it writes the path itself.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use unix::{Error, eprintln, println};

larix::main!(main);

fn list(path: &str) -> Result<(), Error> {
    let mut directory = match unix::list(path) {
        Ok(directory) => directory,
        Err(Error::NotDirectory) => {
            println!("{path}");
            return Ok(());
        }
        Err(error) => return Err(error),
    };
    while let Some(name) = directory.next_name()? {
        // Every directory has these two, for itself and for the one above it.
        if !matches!(name.as_str(), "." | "..") {
            println!("{}", name.as_str());
        }
    }
    directory.close()
}

fn main() {
    let mut failed = false;
    let mut paths = larix::arguments().skip(1).peekable();
    if paths.peek().is_none() {
        failed = list(".").is_err();
    }
    for path in paths {
        if let Err(error) = list(path) {
            eprintln!("ls: {path}: {error}");
            failed = true;
        }
    }
    larix::exit(failed.into());
}
