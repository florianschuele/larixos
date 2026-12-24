// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! The first program of the system. It starts all other programs that the boot loader
//! has loaded, and learns from the kernel when one of them ends.
//!
//! So far, it only reports how they have ended. It does not start anything again yet.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use larix::{BootFile, Channel, Error, LoadError, Message, Process, Program, Received, println};

larix::main!(main);

/// One bit of a notification stands for each program.
const MOST_PROGRAMS: usize = 64;

/// A program that runs at the moment.
struct Running {
    file: BootFile,
    process: Process,
}

fn main() {
    if let Err(error) = run() {
        println!("supervisor: stopped, because {error}");
    }
}

fn run() -> Result<(), Error> {
    // The kernel sends a notification into this channel when a program ends.
    let events = Channel::create()?;
    let mut running = [const { None }; MOST_PROGRAMS];

    for (number, (place, file)) in running.iter_mut().zip(larix::boot_files()?).enumerate() {
        match start(&file, &events, 1 << number) {
            Ok(process) => *place = Some(Running { file, process }),
            Err(error) => println!("supervisor: {} cannot start: {error}", file.name()),
        }
    }

    let mut message = Message::new();
    while running.iter().any(Option::is_some) {
        let Received::Notification(bits) = events.receive(&mut message, None)? else {
            continue; // Nobody else has this channel, so nobody can call.
        };
        for (number, place) in running.iter_mut().enumerate() {
            if bits & (1 << number) == 0 {
                continue;
            }
            if let Some(program) = place.take() {
                println!(
                    "supervisor: {} {}",
                    program.file.name(),
                    program.process.wait()?
                );
            }
        }
    }
    println!("supervisor: all programs have ended");
    Ok(())
}

/// Loads a file as a program and lets it run. The bit comes back in a notification when
/// the program ends.
fn start(file: &BootFile, events: &Channel, bit: u64) -> Result<Process, LoadError> {
    let program = Program::load(file.name(), file.memory(), file.size())?;
    program.process().watch(events, bit)?;
    Ok(program.start()?)
}
