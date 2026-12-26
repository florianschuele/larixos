// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! The console: the keyboard and the screen as one place to read from and to write
//! to, with the requests that files and pipes have.
//!
//! It shows what is typed and lets the person at the keyboard correct the line with
//! backspace. A program that reads gets a line only when Enter has ended it.
//!
//! The keyboard driver notifies the console when keys have arrived, and the console
//! then fetches them. So it never waits for the keyboard, and programs can write
//! while nobody types. For the screen, it still uses the output of the kernel.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use interfaces::console::{ReadReply, Service, serve};
use interfaces::keyboard;
use larix::{Channel, Error, Handle, print_bytes, println};

larix::main!(main);

/// The longest line that can be typed, with the byte that ends it.
const LONGEST_LINE: usize = 256;
/// How many bytes of complete lines the console keeps until a program reads them.
const ROOM: usize = 1024;
const LARGEST_PIECE: usize = 1000;

const ENTER: char = '\n';
const BACKSPACE: char = '\x08';
/// Moves one place back, covers the character there with a space, and moves back
/// again.
const ERASE: &[u8] = b"\x08 \x08";

struct Console {
    keyboard: keyboard::Client,
    /// The line that is being typed. It can still change.
    line: [u8; LONGEST_LINE],
    line_length: usize,
    /// The complete lines that nobody has read yet are in a ring: they start at
    /// `first` and go on at the start of the room when they reach its end.
    room: [u8; ROOM],
    first: usize,
    count: usize,
}

impl Console {
    /// Fetches the keys that the keyboard driver has. If the driver is not there,
    /// nothing is typed.
    fn take_keys(&mut self) {
        while let Ok(key) = self.keyboard.take_key() {
            if !key.found {
                break;
            }
            self.typed(char::from_u32(key.character).unwrap_or('?'));
        }
    }

    /// Takes one typed character into the line, and shows what it changes.
    fn typed(&mut self, character: char) {
        match character {
            ENTER => {
                // A line for which there is no room stays as it is. Enter works again
                // when a program has read.
                if ROOM - self.count <= self.line_length {
                    return;
                }
                self.line[self.line_length] = b'\n';
                for (i, byte) in self.line[..=self.line_length].iter().enumerate() {
                    self.room[(self.first + self.count + i) % ROOM] = *byte;
                }
                self.count += self.line_length + 1;
                self.line_length = 0;
                print_bytes(b"\n");
            }
            BACKSPACE => {
                if self.line_length == 0 {
                    return;
                }
                // A character can have several bytes. All but its first one have
                // these two highest bits.
                self.line_length -= 1;
                while self.line_length > 0 && self.line[self.line_length] & 0xc0 == 0x80 {
                    self.line_length -= 1;
                }
                print_bytes(ERASE);
            }
            character if character >= ' ' => {
                let mut bytes = [0; 4];
                let bytes = character.encode_utf8(&mut bytes).as_bytes();
                // The last place is for the byte that ends the line.
                let end = self.line_length + bytes.len();
                if end >= LONGEST_LINE {
                    return;
                }
                self.line[self.line_length..end].copy_from_slice(bytes);
                self.line_length = end;
                print_bytes(bytes);
            }
            _ => {}
        }
    }
}

/// The requests of other programs. The code that receives them and calls these
/// functions is generated from the description of the interface. A function that
/// returns nothing is called again later, with the same values.
impl Service for Console {
    fn read(&mut self, _position: u64, wanted: u32) -> Option<ReadReply> {
        if self.count == 0 && wanted != 0 {
            return None;
        }
        let mut reply = ReadReply {
            done: true,
            count: 0,
            data: [0; LARGEST_PIECE],
        };
        // Not more than one line at a time, as programs expect it from a terminal.
        let most = self.count.min(wanted as usize).min(LARGEST_PIECE);
        let mut count = 0;
        while count < most {
            let byte = self.room[(self.first + count) % ROOM];
            reply.data[count] = byte;
            count += 1;
            if byte == b'\n' {
                break;
            }
        }
        self.first = (self.first + count) % ROOM;
        self.count -= count;
        reply.count = count as u32;
        Some(reply)
    }

    fn close(&mut self) {}

    fn write(&mut self, _position: u64, count: u32, data: [u8; LARGEST_PIECE]) -> bool {
        let Some(data) = data.get(..count as usize) else {
            return false;
        };
        print_bytes(data);
        true
    }

    /// The only notifications come from the keyboard driver, when keys have arrived.
    fn notified(&mut self, _bits: u64) {
        self.take_keys();
    }
}

fn main() {
    if let Err(error) = run() {
        println!("console: stopped, because {error}");
        larix::exit(1);
    }
}

fn run() -> Result<(), Error> {
    let channel = Channel::from(Handle::from_start(1));
    let mut console = Console {
        keyboard: keyboard::Client::new(Channel::from(Handle::from_start(2))),
        line: [0; LONGEST_LINE],
        line_length: 0,
        room: [0; ROOM],
        first: 0,
        count: 0,
    };
    println!("console: ready");
    // Keys that were typed before this start are waiting in the driver.
    console.take_keys();
    serve(&channel, &mut console)
}
