// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! A driver for PS/2 keyboards. The supervisor gives it the ports of the keyboard
//! controller and its interrupt line, and nothing else.
//!
//! Other programs ask it for the keys, through the interface `keyboard`.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use interfaces::keyboard::{NextKeyReply, Service, TakeKeyReply, serve};
use keyboard::scancode::Decoder;
use larix::{Channel, Error, Handle, Interrupts, Ports, println};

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

/// The bit of the notification that tells another program about new keys.
const NEW_KEYS: u64 = 1;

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

/// Keys that nobody has asked for yet. If it is full, further ones are lost.
const MOST_KEPT: usize = 64;

struct Driver {
    keyboard: Keyboard,
    decoder: Decoder,
    /// The number of each key, and whether it went down.
    typed: [(u16, bool); MOST_KEPT],
    typed_count: usize,
    /// Leads to a program that wants to know when keys arrive. The supervisor decides
    /// whether there is one. Without it, the notifications fail and nothing happens.
    watcher: Channel,
    /// Why the driver has to stop, if it has to.
    failed: Option<Error>,
}

impl Driver {
    /// Takes everything that the controller has, after an interrupt.
    fn read_codes(&mut self) -> Result<(), Error> {
        // First allow the line again, then ask the controller. A code that arrives in
        // between interrupts again. In the other order, it would be lost.
        self.keyboard.line.allow()?;
        let before = self.typed_count;
        while let Some(code) = self.keyboard.next_code()? {
            if let Some(key) = self.decoder.decode(code)
                && self.typed_count < MOST_KEPT
            {
                self.typed[self.typed_count] = key;
                self.typed_count += 1;
            }
        }
        if self.typed_count > before {
            let _ = self.watcher.notify(NEW_KEYS);
        }
        Ok(())
    }
}

/// The requests of other programs. The code that receives them and calls these
/// functions is generated from the description of the interface.
impl Service for Driver {
    fn next_key(&mut self) -> Option<NextKeyReply> {
        if self.typed_count == 0 {
            return None;
        }
        let (key, down) = self.typed[0];
        self.typed.copy_within(1..self.typed_count, 0);
        self.typed_count -= 1;
        Some(NextKeyReply { key, down })
    }

    fn take_key(&mut self) -> TakeKeyReply {
        let key = self.next_key();
        TakeKeyReply {
            found: key.is_some(),
            key: key.as_ref().map_or(0, |key| key.key),
            down: key.is_some_and(|key| key.down),
        }
    }

    /// The only notifications are the interrupts of the keyboard.
    fn notified(&mut self, _bits: u64) {
        if let Err(error) = self.read_codes() {
            self.failed = Some(error);
        }
    }

    fn stopped(&self) -> bool {
        self.failed.is_some()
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
    // Requests of other programs and the interrupts arrive in the same channel. It
    // belongs to the supervisor, so it is still there after a restart of this driver.
    let channel = Channel::from(Handle::from_start(3));
    if !keyboard.set_up()? {
        return Ok(());
    }
    keyboard.line.bind(&channel, INTERRUPT)?;
    // The controller interrupts only when new data arrives. A key pressed before the
    // line above would block it forever.
    keyboard.discard_data()?;
    println!("keyboard: ready");

    let mut driver = Driver {
        keyboard,
        decoder: Decoder::new(),
        typed: [(0, false); MOST_KEPT],
        typed_count: 0,
        watcher: Channel::from(Handle::from_start(4)),
        failed: None,
    };
    serve(&channel, &mut driver)?;
    Err(driver.failed.unwrap_or(Error::Unknown))
}
