// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Shows everything that is typed. It asks the keyboard driver for one key after the
//! other. This stands in for a terminal until there is one.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use interfaces::keyboard::Client;
use keymap::{Keyboard, Layout};
use larix::{Channel, Handle, print, println};

larix::main!(main);

fn main() {
    let keyboard = Client::new(Channel::from(Handle::from_start(1)));
    let mut keys = Keyboard::new(Layout::US);
    // Backspace never goes back further than the start of the line.
    let mut length = 0;
    loop {
        let character = match keyboard.next_key() {
            Ok(key) => match keys.press(key.key, key.down) {
                Some(character) => character,
                None => continue,
            },
            Err(error) => {
                println!("keys: stopped, because {error}");
                larix::exit(1);
            }
        };
        match character {
            '\n' => {
                print(format_args!("\n"));
                length = 0;
            }
            '\x08' if length > 0 => {
                print(format_args!("\x08 \x08"));
                length -= 1;
            }
            '\x08' => {}
            character if character >= ' ' => {
                print(format_args!("{character}"));
                length += 1;
            }
            _ => {}
        }
    }
}
