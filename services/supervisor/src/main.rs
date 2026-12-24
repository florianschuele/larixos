// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! The first program of the system. It starts all other programs that the boot loader
//! has loaded, and learns from the kernel when one of them ends.
//!
//! A program that ends with the result 0 has finished. Every other end is a failure:
//! the program starts again, after a pause that grows with each failure. After too many
//! failures in a short time, it stays off, and the rest of the system keeps running.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use core::time::Duration;

use larix::println;
use larix::{BootFile, Channel, End, Error, LoadError, Message, Process, Program, Received};
use larix::{Interrupts, Ports, Rights};

larix::main!(main);

/// One bit of a notification stands for each program.
const MOST_PROGRAMS: usize = 64;

/// A program that fails this often within this time is not started again.
const MOST_FAILURES: u32 = 5;
const FAILURE_TIME: Duration = Duration::from_secs(60);

/// The pause after the second failure. It doubles with each further one.
const FIRST_PAUSE: Duration = Duration::from_millis(100);

/// What the supervisor needs to start a program.
struct System {
    /// The kernel sends a notification into this channel when a program ends.
    events: Channel,
    /// All devices. Each driver gets only its own part of them.
    ports: Ports,
    lines: Interrupts,
}

impl System {
    /// Gives a driver its device. Which driver gets what is a fixed list for now.
    /// Later, it will come from what the machine reports about itself.
    fn give_devices(&self, name: &str, process: &Process) -> Result<(), Error> {
        if name == "keyboard" {
            // The driver expects them as its handles 1 and 2. This program does not
            // keep them: a line is free again only when no handle for it is left.
            let ports = self.ports.part(0x60, 5)?;
            let line = self.lines.line(1)?;
            process.give(ports.handle(), Rights::READ | Rights::WRITE)?;
            process.give(line.handle(), Rights::CONTROL)?;
        }
        Ok(())
    }
}

enum State {
    Running(Process),
    /// It has failed, and starts again at this time since the start of the system.
    Paused(Duration),
}

/// A program that the supervisor looks after.
struct Child {
    file: BootFile,
    /// The kernel sends this bit when the process ends.
    bit: u64,
    state: State,
    /// How often it has failed since the time in `first_failure`.
    failures: u32,
    first_failure: Duration,
}

impl Child {
    /// Starts a file for the first time. Returns `None` if that is not possible.
    fn new(file: BootFile, system: &System, bit: u64) -> Option<Child> {
        let process = start(&file, system, bit)?;
        Some(Child {
            file,
            bit,
            state: State::Running(process),
            failures: 0,
            first_failure: Duration::ZERO,
        })
    }

    /// Takes note that the process has ended. Returns whether the program will run
    /// again.
    fn ended(&mut self) -> Result<bool, Error> {
        let State::Running(process) = &self.state else {
            return Ok(true);
        };
        let end = process.wait()?;
        let name = self.file.name();
        println!("supervisor: {name} {end}");
        if end == End::Exit(0) {
            return Ok(false);
        }

        let now = larix::now();
        if now.saturating_sub(self.first_failure) > FAILURE_TIME {
            self.failures = 0;
        }
        if self.failures == 0 {
            self.first_failure = now;
        }
        self.failures += 1;
        if self.failures == MOST_FAILURES {
            println!("supervisor: {name} has failed {MOST_FAILURES} times and stays off");
            return Ok(false);
        }

        // No pause after the first failure, then 100 ms, 200 ms, 400 ms and so on.
        let pause = match self.failures {
            1 => Duration::ZERO,
            failures => FIRST_PAUSE * 2u32.pow(failures - 2),
        };
        if pause.is_zero() {
            println!("supervisor: {name} starts again at once");
        } else {
            println!(
                "supervisor: {name} starts again in {} ms",
                pause.as_millis()
            );
        }
        self.state = State::Paused(now + pause);
        Ok(true)
    }

    /// Starts the program again if its pause is over. Returns false if that fails.
    fn resume(&mut self, system: &System) -> bool {
        match self.state {
            State::Paused(until) if until <= larix::now() => {
                let Some(process) = start(&self.file, system, self.bit) else {
                    return false;
                };
                self.state = State::Running(process);
                true
            }
            _ => true,
        }
    }

    /// How long its pause still lasts, if it has one.
    fn pause_left(&self) -> Option<Duration> {
        match self.state {
            State::Paused(until) => Some(until.saturating_sub(larix::now())),
            State::Running(_) => None,
        }
    }
}

fn main() {
    if let Err(error) = run() {
        println!("supervisor: stopped, because {error}");
    }
}

fn run() -> Result<(), Error> {
    let system = System {
        events: Channel::create()?,
        ports: Ports::all(),
        lines: Interrupts::all(),
    };
    let mut children = [const { None }; MOST_PROGRAMS];
    for (number, (place, file)) in children.iter_mut().zip(larix::boot_files()?).enumerate() {
        *place = Child::new(file, &system, 1 << number);
    }

    let mut message = Message::new();
    while children.iter().any(Option::is_some) {
        // Waits for the end of a program, but not longer than the shortest pause.
        let shortest_pause = children
            .iter()
            .flatten()
            .filter_map(Child::pause_left)
            .min();
        let bits = match system.events.receive(&mut message, shortest_pause) {
            Ok(Received::Notification(bits)) => bits,
            // Nobody else has this channel, so nobody can call.
            Ok(Received::Call(_)) => 0,
            Err(Error::TimeOver) => 0,
            Err(error) => return Err(error),
        };
        for place in &mut children {
            let Some(child) = place else {
                continue;
            };
            let mut stays = true;
            if bits & child.bit != 0 {
                stays = child.ended()?;
            }
            if stays {
                stays = child.resume(&system);
            }
            if !stays {
                *place = None;
            }
        }
    }
    println!("supervisor: all programs have ended");
    Ok(())
}

/// Loads a file as a program and lets it run. The bit comes back in a notification when
/// the program ends. Returns `None` after reporting why it cannot start.
fn start(file: &BootFile, system: &System, bit: u64) -> Option<Process> {
    let load = || -> Result<Process, LoadError> {
        let program = Program::load(file.name(), file.memory(), file.size())?;
        system.give_devices(file.name(), program.process())?;
        program.process().watch(&system.events, bit)?;
        Ok(program.start()?)
    };
    match load() {
        Ok(process) => Some(process),
        Err(error) => {
            println!("supervisor: {} cannot start: {error}", file.name());
            None
        }
    }
}
