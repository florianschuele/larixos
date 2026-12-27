// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! The rules of a console, for every program that is one: the console of the
//! system, and a terminal in a window (D16).
//!
//! [`Typing`] takes the keys and decides what readers get. It shows what is typed
//! and lets the person at the keyboard correct the line: with backspace and
//! delete, and with the arrow keys, which also bring back the lines that were
//! typed before. A program that reads gets a line only when Enter has ended it.
//! Ctrl+D ends the input, and Ctrl+C stops what is going on: the readers get
//! nothing more, and the shell that has asked for it is notified.
//!
//! [`TextScreen`] shows text in rows and columns on a picture.

#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

mod line;
mod screen;

use interfaces::console::{ReadReply, TakeReply};
use keymap::{self as keys, Keyboard, Layout};
use larix::{Channel, Handle};

pub use crate::line::Show;
use crate::line::{LONGEST_LINE, Line};
pub use crate::screen::TextScreen;

/// How many bytes of complete lines are kept until a program reads them.
const ROOM: usize = 1024;
const LARGEST_PIECE: usize = 1000;

const ENTER: char = '\n';
const BACKSPACE: char = '\x08';
/// What the keys give for Ctrl+C and Ctrl+D.
const INTERRUPT: char = '\x03';
const END_OF_INPUT: char = '\x04';

/// What is typed, and what programs can read of it.
pub struct Typing {
    /// Turns the keys into characters.
    keys: Keyboard,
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

impl Default for Typing {
    fn default() -> Typing {
        Typing::new()
    }
}

impl Typing {
    /// Nothing is typed yet.
    pub fn new() -> Typing {
        Typing {
            keys: Keyboard::new(Layout::US),
            line: Line::new(),
            room: [0; ROOM],
            first: 0,
            count: 0,
            ended: false,
            interrupted: false,
            raw: false,
            watcher: None,
        }
    }

    /// Takes a key that goes down or comes up, by its number. What that changes on
    /// the screen goes to `show`, as bytes for a [`TextScreen`].
    pub fn key(&mut self, number: u16, down: bool, show: Show) {
        if let Some(character) = self.keys.press(number, down) {
            self.typed(character, show);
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
    /// [`key`](Typing::key) calls this. A program that gets characters from
    /// somewhere else can call it too.
    pub fn typed(&mut self, character: char, show: Show) {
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
                    self.end_line(true, show);
                    show(b"\n");
                }
                return;
            }
            END_OF_INPUT if self.line.text().is_empty() => {
                self.ended = true;
                return;
            }
            END_OF_INPUT => {
                if self.hand_over_line(false) {
                    self.end_line(false, show);
                }
                return;
            }
            INTERRUPT => {
                self.end_line(false, show);
                show(b"^C\n");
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
        let line = &mut self.line;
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
    fn end_line(&mut self, keep: bool, show: Show) {
        self.line.go_to_end(show);
        self.line.finish(keep);
    }

    /// Answers a program that reads. `None` means that it has to wait: the same
    /// request is asked again later.
    pub fn read(&mut self, wanted: u32) -> Option<ReadReply> {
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

    /// Answers a program that takes what was typed without waiting.
    pub fn take(&mut self, wanted: u32) -> TakeReply {
        let mut reply = TakeReply {
            done: true,
            count: 0,
            data: [0; LARGEST_PIECE],
        };
        // The same as reading, when it does not have to wait.
        if self.count != 0
            && let Some(read) = self.read(wanted)
        {
            reply.count = read.count;
            reply.data = read.data;
        }
        reply
    }

    /// Switches between whole lines and single keys.
    pub fn set_raw(&mut self, raw: bool) {
        // A shell asks for whole lines before each prompt. What was typed ahead of
        // that prompt stays.
        if self.raw != raw {
            self.raw = raw;
            self.line.finish(false);
        }
    }

    /// Takes note of who wants a notification for Ctrl+C. Returns whether there is
    /// somebody now.
    pub fn watch_interrupt(&mut self, watcher: Option<Handle>, bits: u64) -> bool {
        self.watcher = watcher.map(|handle| (Channel::from(handle), bits));
        self.watcher.is_some()
    }

    /// The readers that waited when Ctrl+C was typed have their answer now. Later
    /// ones wait again.
    pub fn asked_again(&mut self) {
        self.interrupted = false;
    }
}
