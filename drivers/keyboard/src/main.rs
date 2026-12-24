// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! A driver for PS/2 keyboards. The supervisor gives it the ports of the keyboard
//! controller and its interrupt line, and nothing else.
//!
//! So far, it shows what is typed. It cannot pass keys on to other programs yet.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use keyboard::scancode::Decoder;
use larix::{Channel, Error, Handle, Interrupts, Message, Ports, Received, print, println};

larix::main!(main);

const DATA_PORT: u16 = 0x60;
const STATUS_PORT: u16 = 0x64; // When reading.
const COMMAND_PORT: u16 = 0x64; // When writing.

// Bits of the status.
const DATA_READY: u8 = 1 << 0; // The controller has something for the CPU.
const BUSY: u8 = 1 << 1; // It has not yet read what the CPU sent.
const FROM_MOUSE: u8 = 1 << 5;
const NO_CONTROLLER: u8 = 0xff; // An empty port returns only ones.

// Commands for the controller.
const READ_SETTINGS: u8 = 0x20;
const WRITE_SETTINGS: u8 = 0x60;
const MOUSE_OFF: u8 = 0xa7;
const KEYBOARD_OFF: u8 = 0xad;
const KEYBOARD_ON: u8 = 0xae;

// Bits of the settings.
const KEYBOARD_INTERRUPT: u8 = 1 << 0;
const MOUSE_INTERRUPT: u8 = 1 << 1;
const KEYBOARD_DISABLED: u8 = 1 << 4;
const MOUSE_DISABLED: u8 = 1 << 5;
const TRANSLATE: u8 = 1 << 6; // Always deliver the codes that the decoder knows.

/// The bit of the notification for an interrupt.
const INTERRUPT: u64 = 1;

/// What the driver has got from the supervisor.
struct Keyboard {
    ports: Ports,
    line: Interrupts,
}

impl Keyboard {
    /// Waits until the bits of the status have a value. Returns false if that takes
    /// too long.
    fn wait_for(&self, bits: u8, value: u8) -> Result<bool, Error> {
        const MOST_TRIES: u32 = 10_000;
        for _ in 0..MOST_TRIES {
            if self.ports.read(STATUS_PORT)? & bits == value {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn send(&self, port: u16, value: u8) -> Result<bool, Error> {
        if !self.wait_for(BUSY, 0)? {
            return Ok(false);
        }
        self.ports.write(port, value)?;
        Ok(true)
    }

    fn discard_data(&self) -> Result<(), Error> {
        const MOST_BYTES: u32 = 64;
        for _ in 0..MOST_BYTES {
            if self.ports.read(STATUS_PORT)? & DATA_READY == 0 {
                break;
            }
            self.ports.read(DATA_PORT)?;
        }
        Ok(())
    }

    /// Returns false if there is no keyboard controller, or if it does not answer.
    fn set_up(&self) -> Result<bool, Error> {
        if self.ports.read(STATUS_PORT)? == NO_CONTROLLER {
            return Ok(false);
        }
        // Both devices are off for the moment, so that a key press cannot be mistaken
        // for the settings.
        if !self.send(COMMAND_PORT, KEYBOARD_OFF)? || !self.send(COMMAND_PORT, MOUSE_OFF)? {
            return Ok(false);
        }
        self.discard_data()?;
        if !self.send(COMMAND_PORT, READ_SETTINGS)? || !self.wait_for(DATA_READY, DATA_READY)? {
            return Ok(false);
        }
        let mut settings = self.ports.read(DATA_PORT)?;
        settings |= KEYBOARD_INTERRUPT | MOUSE_DISABLED | TRANSLATE;
        settings &= !(MOUSE_INTERRUPT | KEYBOARD_DISABLED);
        Ok(self.send(COMMAND_PORT, WRITE_SETTINGS)?
            && self.send(DATA_PORT, settings)?
            && self.send(COMMAND_PORT, KEYBOARD_ON)?)
    }

    /// Returns the next code of the keyboard, if the controller has one.
    fn next_code(&self) -> Result<Option<u8>, Error> {
        loop {
            let status = self.ports.read(STATUS_PORT)?;
            if status & DATA_READY == 0 {
                return Ok(None);
            }
            let code = self.ports.read(DATA_PORT)?;
            if status & FROM_MOUSE == 0 {
                return Ok(Some(code));
            }
        }
    }
}

/// Shows everything that is typed. Backspace never goes back further than the start
/// of the line.
struct Echo {
    length: usize,
}

impl Echo {
    fn show(&mut self, character: char) {
        match character {
            '\n' => {
                print(format_args!("\n"));
                self.length = 0;
            }
            '\x08' if self.length > 0 => {
                print(format_args!("\x08 \x08"));
                self.length -= 1;
            }
            '\x08' => {}
            character if character >= ' ' => {
                print(format_args!("{character}"));
                self.length += 1;
            }
            _ => {}
        }
    }
}

fn main() {
    match run() {
        Ok(()) => println!("keyboard: no keyboard found"),
        Err(error) => {
            println!("keyboard: stopped, because {error}");
            larix::exit(1);
        }
    }
}

/// Returns only if there is no keyboard, or after an error.
fn run() -> Result<(), Error> {
    let keyboard = Keyboard {
        ports: Ports::from(Handle::from_start(1)),
        line: Interrupts::from(Handle::from_start(2)),
    };
    if !keyboard.set_up()? {
        return Ok(());
    }
    let events = Channel::create()?;
    keyboard.line.bind(&events, INTERRUPT)?;
    // The controller interrupts only when new data arrives. A key pressed before the
    // line above would block it forever.
    keyboard.discard_data()?;
    println!("keyboard: ready, US layout");

    let mut decoder = Decoder::new();
    let mut echo = Echo { length: 0 };
    let mut message = Message::new();
    loop {
        let Received::Notification(_) = events.receive(&mut message, None)? else {
            continue; // Nobody else has this channel, so nobody can call.
        };
        // First allow the line again, then ask the controller. A code that arrives in
        // between interrupts again. In the other order, it would be lost.
        keyboard.line.allow()?;
        while let Some(code) = keyboard.next_code()? {
            if let Some(character) = decoder.decode(code) {
                echo.show(character);
            }
        }
    }
}
