// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Starts the shell from the disk and lets it carry out the commands in a file. The
//! file is `tests/script`, which the build puts on the disk.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use larix::{End, println};
use unix::Error;

larix::main!(main);

fn main() {
    match run() {
        Ok(End::Exit(0)) => println!("scripter: the shell ran the script"),
        Ok(end) => println!("scripter: WRONG RESULT: the shell {end}"),
        Err(error) => println!("scripter: WRONG RESULT: {error}"),
    }
}

fn run() -> Result<End, Error> {
    let shell = unix::start(
        "/bin/shell",
        &["shell", "/scripts/test"],
        &unix::input(),
        &unix::output(),
        &unix::errors(),
    )?;
    Ok(shell.wait()?)
}
