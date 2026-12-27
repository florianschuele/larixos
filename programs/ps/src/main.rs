// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Lists the running processes: their numbers, their priorities, the memory that is
//! mapped into them, the time for which they have used the CPU, and their names.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use unix::{eprintln, println};

larix::main!(main);

fn main() {
    println!(
        "{:>4} {:>4} {:>9} {:>10}  NAME",
        "ID", "PRIO", "MEMORY", "TIME"
    );
    let mut after = 0;
    loop {
        match unix::process_after(after) {
            Ok(Some(process)) => {
                let time = process.time.as_millis();
                println!(
                    "{:>4} {:>4} {:>7} K {:>6}.{:03} s  {}",
                    process.number,
                    process.priority,
                    process.memory / 1024,
                    time / 1000,
                    time % 1000,
                    process.name.as_str()
                );
                after = process.number;
            }
            Ok(None) => break,
            Err(error) => {
                eprintln!("ps: {error}");
                larix::exit(1);
            }
        }
    }
}
