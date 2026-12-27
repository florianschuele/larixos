// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! The driver for the keyboard controller of a PC, with its PS/2 keyboard and its
//! PS/2 mouse (D16). The supervisor gives it the ports of the controller and the
//! interrupt lines of the two devices, and nothing else.
//!
//! Other programs ask it for keys through the interface `keyboard`, and for what the
//! mouse does through the interface `mouse`. Both arrive in the same channel. The
//! label of the handle that a caller uses tells which of the two it speaks.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use ::keyboard::scancode::Decoder;
use interfaces::keyboard::{self, TakeKeyReply};
use interfaces::mouse::{self, TakeReply};
use larix::{Channel, Error, Handle, Interrupts, Message, Ports, Received, println};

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
const MOUSE_ON: u8 = 0xa8;
const TO_MOUSE: u8 = 0xd4; // The next byte for the data port goes to the mouse.

// Commands for the mouse, and its answer to each of them.
const MOUSE_DEFAULTS: u8 = 0xf6;
const MOUSE_REPORT: u8 = 0xf4;
const MOUSE_DONE: u8 = 0xfa;
const KEYBOARD_OFF: u8 = 0xad;
const KEYBOARD_ON: u8 = 0xae;

// Bits of the settings.
const KEYBOARD_INTERRUPT: u8 = 1 << 0;
const MOUSE_INTERRUPT: u8 = 1 << 1;
const KEYBOARD_DISABLED: u8 = 1 << 4;
const MOUSE_DISABLED: u8 = 1 << 5;
const TRANSLATE: u8 = 1 << 6; // Always deliver the codes that the decoder knows.

/// The bits of the notifications for the interrupts of the two devices.
const KEYBOARD_INTERRUPTS: u64 = 1;
const MOUSE_INTERRUPTS: u64 = 2;

/// A handle with this label is for the interface of the mouse.
const FOR_MOUSE: u64 = 1;

/// The bit of the notification that tells another program about new keys and about
/// what the mouse has done.
const NEW_INPUT: u64 = 1;

/// What the driver has got from the supervisor.
struct Keyboard {
    ports: Ports,
    line: Interrupts,
    mouse_line: Interrupts,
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
        settings |= KEYBOARD_INTERRUPT | MOUSE_INTERRUPT | TRANSLATE;
        settings &= !(KEYBOARD_DISABLED | MOUSE_DISABLED);
        Ok(self.send(COMMAND_PORT, WRITE_SETTINGS)?
            && self.send(DATA_PORT, settings)?
            && self.send(COMMAND_PORT, KEYBOARD_ON)?
            && self.send(COMMAND_PORT, MOUSE_ON)?)
    }

    /// Sends a command to the mouse. Returns whether the mouse has answered.
    fn tell_mouse(&self, command: u8) -> Result<bool, Error> {
        if !self.send(COMMAND_PORT, TO_MOUSE)? || !self.send(DATA_PORT, command)? {
            return Ok(false);
        }
        Ok(self.wait_for(DATA_READY, DATA_READY)? && self.ports.read(DATA_PORT)? == MOUSE_DONE)
    }

    /// Lets the mouse report what it does. Returns false if there is no mouse.
    fn set_up_mouse(&self) -> Result<bool, Error> {
        Ok(self.tell_mouse(MOUSE_DEFAULTS)? && self.tell_mouse(MOUSE_REPORT)?)
    }

    /// Returns the next byte that the controller has, if there is one, and whether
    /// it comes from the mouse.
    fn next_byte(&self) -> Result<Option<(u8, bool)>, Error> {
        let status = self.ports.read(STATUS_PORT)?;
        if status & DATA_READY == 0 {
            return Ok(None);
        }
        Ok(Some((
            self.ports.read(DATA_PORT)?,
            status & FROM_MOUSE != 0,
        )))
    }
}

/// Keys that nobody has asked for yet. If it is full, further ones are lost.
const MOST_KEPT: usize = 64;

/// What the mouse has done and nobody has asked for yet. If it is full, the newest
/// movement is added to the last entry.
const MOST_KEPT_OF_MOUSE: usize = 32;

/// A movement of the mouse, and the buttons that are held down after it.
#[derive(Clone, Copy, Default)]
struct Movement {
    right: i32,
    down: i32,
    buttons: u8,
}

struct Driver {
    keyboard: Keyboard,
    decoder: Decoder,
    /// The number of each key, and whether it went down.
    typed: [(u16, bool); MOST_KEPT],
    typed_count: usize,
    /// The bytes of what the mouse is reporting at the moment. It reports in three
    /// bytes: the buttons and the signs, the way to the right, and the way up.
    report: [u8; 3],
    report_length: usize,
    moved: [Movement; MOST_KEPT_OF_MOUSE],
    moved_count: usize,
    /// Leads to a program that wants to know when keys arrive or the mouse does
    /// something. The supervisor decides whether there is one. Without it, the
    /// notifications fail and nothing happens.
    watcher: Channel,
}

impl Driver {
    /// Takes a byte of the mouse. With the third one, a report is complete.
    fn mouse_byte(&mut self, byte: u8) {
        const BUTTONS: u8 = 0b111;
        const ALWAYS_SET: u8 = 1 << 3;
        const RIGHT_IS_NEGATIVE: u8 = 1 << 4;
        const UP_IS_NEGATIVE: u8 = 1 << 5;
        // The first byte of a report has this bit. Without it, the bytes are out of
        // step, and this one is left out.
        if self.report_length == 0 && byte & ALWAYS_SET == 0 {
            return;
        }
        self.report[self.report_length] = byte;
        self.report_length += 1;
        if self.report_length < self.report.len() {
            return;
        }
        self.report_length = 0;
        let [first, right, up] = self.report;
        // Each way has nine bits. The highest one, the sign, is in the first byte.
        let way = |byte: u8, negative: bool| i32::from(byte) - if negative { 256 } else { 0 };
        let movement = Movement {
            right: way(right, first & RIGHT_IS_NEGATIVE != 0),
            down: -way(up, first & UP_IS_NEGATIVE != 0),
            buttons: first & BUTTONS,
        };
        // Movements with the same buttons as before become one, and so does every
        // movement for which there is no room.
        let full = self.moved_count == self.moved.len();
        match self.moved[..self.moved_count].last_mut() {
            Some(last) if last.buttons == movement.buttons || full => {
                last.right += movement.right;
                last.down += movement.down;
                last.buttons = movement.buttons;
            }
            _ => {
                self.moved[self.moved_count] = movement;
                self.moved_count += 1;
            }
        }
    }

    /// Takes everything that the controller has, after interrupts with these bits.
    fn interrupted(&mut self, bits: u64) -> Result<(), Error> {
        // First allow the lines again, then ask the controller. A byte that arrives in
        // between interrupts again. In the other order, it would be lost.
        if bits & KEYBOARD_INTERRUPTS != 0 {
            self.keyboard.line.allow()?;
        }
        if bits & MOUSE_INTERRUPTS != 0 {
            self.keyboard.mouse_line.allow()?;
        }
        let before = (self.typed_count, self.moved_count);
        let mut mouse_moved = false;
        while let Some((byte, from_mouse)) = self.keyboard.next_byte()? {
            mouse_moved |= from_mouse;
            if from_mouse {
                self.mouse_byte(byte);
            } else if let Some(key) = self.decoder.decode(byte)
                && self.typed_count < MOST_KEPT
            {
                self.typed[self.typed_count] = key;
                self.typed_count += 1;
            }
        }
        if (self.typed_count, self.moved_count) != before || mouse_moved {
            let _ = self.watcher.notify(NEW_INPUT);
        }
        Ok(())
    }
}

/// The requests for the keyboard. The code that reads them and calls these functions
/// is generated from the description of the interface.
impl keyboard::Service for Driver {
    fn take_key(&mut self) -> TakeKeyReply {
        if self.typed_count == 0 {
            return TakeKeyReply {
                found: false,
                key: 0,
                down: false,
            };
        }
        let (key, down) = self.typed[0];
        self.typed.copy_within(1..self.typed_count, 0);
        self.typed_count -= 1;
        TakeKeyReply {
            found: true,
            key,
            down,
        }
    }
}

/// The requests for the mouse.
impl mouse::Service for Driver {
    fn take(&mut self) -> TakeReply {
        if self.moved_count == 0 {
            return TakeReply {
                found: false,
                right: 0,
                down: 0,
                buttons: 0,
            };
        }
        let first = self.moved[0];
        self.moved.copy_within(1..self.moved_count, 0);
        self.moved_count -= 1;
        TakeReply {
            found: true,
            right: first.right,
            down: first.down,
            buttons: first.buttons,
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
        mouse_line: Interrupts::from(Handle::from_start(3)),
    };
    // Requests of other programs and the interrupts arrive in the same channel. It
    // belongs to the supervisor, so it is still there after a restart of this driver.
    let channel = Channel::from(Handle::from_start(4));
    if !keyboard.set_up()? {
        return Ok(());
    }
    let has_mouse = keyboard.set_up_mouse()?;
    keyboard.line.bind(&channel, KEYBOARD_INTERRUPTS)?;
    keyboard.mouse_line.bind(&channel, MOUSE_INTERRUPTS)?;
    // The controller interrupts only when new data arrives. A key pressed before the
    // lines above would block it forever.
    keyboard.discard_data()?;
    match has_mouse {
        true => println!("keyboard: ready, with a mouse"),
        false => println!("keyboard: ready"),
    }

    let mut driver = Driver {
        keyboard,
        decoder: Decoder::new(),
        typed: [(0, false); MOST_KEPT],
        typed_count: 0,
        report: [0; 3],
        report_length: 0,
        moved: [Movement::default(); MOST_KEPT_OF_MOUSE],
        moved_count: 0,
        watcher: Channel::from(Handle::from_start(5)),
    };
    // Two interfaces in one channel need a loop of their own. The generated code
    // answers each request, and the label says for which interface it is.
    let mut message = Message::new();
    loop {
        match channel.receive(&mut message, None)? {
            Received::Notification(bits) => driver.interrupted(bits)?,
            Received::Call(caller) if message.label() == FOR_MOUSE => {
                mouse::answer_call(&mut driver, &mut message, caller)?;
            }
            Received::Call(caller) => keyboard::answer_call(&mut driver, &mut message, caller)?,
        }
    }
}
