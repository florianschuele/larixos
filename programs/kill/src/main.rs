// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Ends processes. The arguments are their numbers, as `ps` shows them.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use unix::eprintln;

larix::main!(main);

fn main() {
    let mut failed = false;
    let mut numbers = larix::arguments().skip(1).peekable();
    if numbers.peek().is_none() {
        eprintln!("kill: the number of a process is missing");
        failed = true;
    }
    for text in numbers {
        let Ok(number) = text.parse() else {
            eprintln!("kill: {text}: this is not a number");
            failed = true;
            continue;
        };
        if let Err(error) = unix::end_process(number) {
            eprintln!("kill: {text}: {error}");
            failed = true;
        }
    }
    larix::exit(failed.into());
}
