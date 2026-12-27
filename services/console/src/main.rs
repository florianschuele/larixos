// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! The console: the keyboard and the screen as one place to read from and to write
//! to, with the requests that files and pipes have.
//!
//! It shows what is typed and lets the person at the keyboard correct the line: with
//! backspace and delete, and with the arrow keys, which also bring back the lines
//! that were typed before. A program that reads gets a line only when Enter has ended it. Ctrl+D
//! ends the input, and Ctrl+C stops what is going on: the readers get nothing more,
//! and the shell that has asked for it is notified.
//!
//! The keyboard driver notifies the console when keys have arrived, and the console
//! then fetches them. So it never waits for the keyboard, and programs can write
//! while nobody types.
//!
//! The console draws its text into the memory of the screen, which it gets from the
//! driver for the screen (D16). Without such a driver, the kernel shows the text.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

mod line;
mod screen;

use draw::Picture;
use interfaces::console::{ReadReply, Service, TakeReply, serve};
use interfaces::display;
use interfaces::keyboard;
use keymap::{self as keys, Keyboard, Layout};
use larix::{Channel, Error, Handle, Memory, ScreenLayout, print_bytes, println};

use crate::line::{LONGEST_LINE, Line};
use crate::screen::TextScreen;

larix::main!(main);

/// How many bytes of complete lines the console keeps until a program reads them.
const ROOM: usize = 1024;
const LARGEST_PIECE: usize = 1000;

const ENTER: char = '\n';
const BACKSPACE: char = '\x08';
/// What the keyboard driver sends for Ctrl+C and Ctrl+D.
const INTERRUPT: char = '\x03';
const END_OF_INPUT: char = '\x04';

/// The bits of the notifications: the keyboard driver has keys, and the driver for
/// the screen has started and the screen is empty.
const NEW_KEYS: u64 = 1;
const SCREEN_IS_NEW: u64 = 2;

/// Where the console shows text. The serial port always gets it, through the
/// kernel. The screen gets it if there is a driver for the screen: the kernel has
/// given the screen away then and draws nothing on it any more.
struct Output {
    display: display::Client,
    screen: Option<TextScreen>,
}

impl Output {
    /// Asks the driver for the screen and returns it, ready for drawing. Returns
    /// `None` if there is no such driver.
    fn picture(&self) -> Option<Picture> {
        let layout = self.display.layout().ok()?;
        let memory = Memory::from(self.display.screen().ok()??);
        let layout = ScreenLayout {
            width: layout.width,
            height: layout.height,
            stride: layout.stride,
            red_shift: layout.red_shift,
            green_shift: layout.green_shift,
            blue_shift: layout.blue_shift,
        };
        Picture::new(&memory, layout).ok()
    }

    /// Starts to use the screen, or draws the text again on a screen that is new.
    fn connect(&mut self) {
        let Some(picture) = self.picture() else {
            return;
        };
        match &mut self.screen {
            Some(screen) => screen.draw_again(picture),
            None => self.screen = Some(TextScreen::new(picture)),
        }
    }

    fn show(&mut self, bytes: &[u8]) {
        print_bytes(bytes);
        if let Some(screen) = &mut self.screen {
            for byte in bytes {
                screen.put(*byte);
            }
        }
    }
}

struct Console {
    keyboard: keyboard::Client,
    /// Turns the keys that the driver reports into characters.
    keys: Keyboard,
    output: Output,
    /// The line that is being typed. It can still change.
    line: Line,
    /// The complete lines that nobody has read yet are in a ring: they start at
    /// `first` and go on at the start of the room when they reach its end.
    room: [u8; ROOM],
    first: usize,
    count: usize,
    /// Ctrl+D was typed at the start of a line. The next reader that finds nothing
    /// gets 0 bytes, which says that the input has ended.
    ended: bool,
    /// Ctrl+C was typed just now. The readers that wait get 0 bytes.
    interrupted: bool,
    /// Every key goes to the readers at once, and nothing is shown, see the
    /// description of the interface.
    raw: bool,
    /// Who wants a notification for Ctrl+C, and with which bits.
    watcher: Option<(Channel, u64)>,
}

impl Console {
    /// Fetches the keys that the keyboard driver has. If the driver is not there,
    /// nothing is typed.
    fn take_keys(&mut self) {
        while let Ok(key) = self.keyboard.take_key() {
            if !key.found {
                break;
            }
            if let Some(character) = self.keys.press(key.key, key.down) {
                self.typed(character);
            }
        }
    }

    /// Adds bytes to those that programs can read. Returns false, and adds nothing,
    /// if there is no room for all of them.
    fn hand_over(&mut self, bytes: &[u8]) -> bool {
        if ROOM - self.count < bytes.len() {
            return false;
        }
        for (i, byte) in bytes.iter().enumerate() {
            self.room[(self.first + self.count + i) % ROOM] = *byte;
        }
        self.count += bytes.len();
        true
    }

    /// Hands the line that is being typed over to the readers, with or without the
    /// byte that ends a line. Returns false if there is no room for it.
    fn hand_over_line(&mut self, complete: bool) -> bool {
        let mut bytes = [0; LONGEST_LINE];
        let text = self.line.text();
        let length = text.len() + usize::from(complete);
        bytes[..text.len()].copy_from_slice(text);
        bytes[text.len()] = b'\n';
        self.hand_over(&bytes[..length])
    }

    /// Takes one typed character into the line, and shows what it changes.
    fn typed(&mut self, character: char) {
        if self.raw && character != INTERRUPT {
            // Programs get the keys without a character as terminals send them.
            let mut bytes = [0; 4];
            let bytes: &[u8] = match character {
                keys::UP => b"\x1b[A",
                keys::DOWN => b"\x1b[B",
                keys::RIGHT => b"\x1b[C",
                keys::LEFT => b"\x1b[D",
                keys::HOME => b"\x1b[H",
                keys::END => b"\x1b[F",
                keys::DELETE => b"\x1b[3~",
                character => character.encode_utf8(&mut bytes).as_bytes(),
            };
            self.hand_over(bytes);
            return;
        }
        match character {
            ENTER => {
                // A line for which there is no room stays as it is. Enter works again
                // when a program has read.
                if self.hand_over_line(true) {
                    self.end_line(true);
                    self.output.show(b"\n");
                }
                return;
            }
            END_OF_INPUT if self.line.text().is_empty() => {
                self.ended = true;
                return;
            }
            END_OF_INPUT => {
                if self.hand_over_line(false) {
                    self.end_line(false);
                }
                return;
            }
            INTERRUPT => {
                self.end_line(false);
                self.output.show(b"^C\n");
                self.count = 0;
                self.ended = false;
                self.raw = false;
                self.interrupted = true;
                if let Some((watcher, bits)) = &self.watcher {
                    // The program that has asked can be gone.
                    let _ = watcher.notify(*bits);
                }
                return;
            }
            _ => {}
        }
        let Console { line, output, .. } = self;
        let show: line::Show = &mut |bytes| output.show(bytes);
        match character {
            BACKSPACE => line.erase_before(show),
            keys::DELETE => line.erase_here(show),
            keys::LEFT => line.left(show),
            keys::RIGHT => line.right(show),
            keys::HOME => line.go_to_start(show),
            keys::END => line.go_to_end(show),
            keys::UP => line.older(show),
            keys::DOWN => line.newer(show),
            character if character >= ' ' => line.insert(character, show),
            _ => {}
        }
    }

    /// Leaves the line that is being typed as the screen shows it, with the position
    /// behind it, and starts a new one. With `keep`, the line can come back later.
    fn end_line(&mut self, keep: bool) {
        let Console { line, output, .. } = self;
        line.go_to_end(&mut |bytes| output.show(bytes));
        line.finish(keep);
    }
}

/// The requests of other programs. The code that receives them and calls these
/// functions is generated from the description of the interface. A function that
/// returns nothing is called again later, with the same values.
impl Service for Console {
    fn read(&mut self, _position: u64, wanted: u32) -> Option<ReadReply> {
        let mut reply = ReadReply {
            done: true,
            count: 0,
            data: [0; LARGEST_PIECE],
        };
        if self.count == 0 && wanted != 0 {
            if self.interrupted {
                return Some(reply);
            }
            if !self.ended {
                return None;
            }
            self.ended = false;
            return Some(reply);
        }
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
        self.output.show(data);
        true
    }

    fn set_raw(&mut self, raw: bool) -> bool {
        // A shell asks for whole lines before each prompt. What was typed ahead of
        // that prompt stays.
        if self.raw != raw {
            self.raw = raw;
            self.line.finish(false);
        }
        true
    }

    fn take(&mut self, wanted: u32) -> TakeReply {
        let mut reply = TakeReply {
            done: true,
            count: 0,
            data: [0; LARGEST_PIECE],
        };
        // The same as reading, when it does not have to wait.
        if self.count != 0
            && let Some(read) = self.read(0, wanted)
        {
            reply.count = read.count;
            reply.data = read.data;
        }
        reply
    }

    fn watch_interrupt(&mut self, watcher: Option<Handle>, bits: u64) -> bool {
        self.watcher = watcher.map(|handle| (Channel::from(handle), bits));
        self.watcher.is_some()
    }

    fn notified(&mut self, bits: u64) {
        if bits & SCREEN_IS_NEW != 0 {
            self.output.connect();
        }
        if bits & NEW_KEYS != 0 {
            self.take_keys();
        }
    }

    /// The readers that waited when Ctrl+C was typed have their answer now. Later
    /// ones wait again.
    fn asked_again(&mut self) {
        self.interrupted = false;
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
        keys: Keyboard::new(Layout::US),
        output: Output {
            display: display::Client::new(Channel::from(Handle::from_start(3))),
            screen: None,
        },
        line: Line::new(),
        room: [0; ROOM],
        first: 0,
        count: 0,
        ended: false,
        raw: false,
        interrupted: false,
        watcher: None,
    };
    console.output.connect();
    println!("console: ready");
    // Keys that were typed before this start are waiting in the driver.
    console.take_keys();
    serve(&channel, &mut console)
}
