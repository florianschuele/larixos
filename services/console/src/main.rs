// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! The console: the keyboard and the screen as one place to read from and to write
//! to, with the requests that files and pipes have.
//!
//! The rules for what is typed and for the text on the screen are in the library
//! `text`, which a terminal in a window uses too.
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

use draw::Picture;
use interfaces::console::{ReadReply, Service, TakeReply, serve};
use interfaces::display;
use interfaces::keyboard;
use larix::{Channel, Error, Handle, Memory, ScreenLayout, print_bytes, println};

use text::{TextScreen, Typing};

larix::main!(main);

const LARGEST_PIECE: usize = 1000;

/// The bits of the notifications: the keyboard driver has keys, and the driver for
/// the screen has started and the screen is empty.
const NEW_KEYS: u64 = 1;
const SCREEN_IS_NEW: u64 = 2;

/// Where the console shows text. The serial port always gets it, through the
/// kernel. The screen gets it if there is a driver for the screen: the kernel has
/// given the screen away then and draws nothing on it any more.
struct Output {
    display: display::Client,
    /// The text on the screen, and the screen to draw it on.
    screen: Option<(TextScreen, Picture)>,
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
        let Some(mut new) = self.picture() else {
            return;
        };
        match &mut self.screen {
            Some((text, picture)) => {
                text.draw_again(&mut new);
                *picture = new;
            }
            None => self.screen = Some((TextScreen::new(&new), new)),
        }
    }

    fn show(&mut self, bytes: &[u8]) {
        print_bytes(bytes);
        if let Some((text, picture)) = &mut self.screen {
            for byte in bytes {
                text.put(picture, *byte);
            }
            // Nobody has to be told about what has changed on the screen itself.
            let _ = text.take_changed();
        }
    }
}

struct Console {
    keyboard: keyboard::Client,
    output: Output,
    /// The rules for what is typed and what programs read of it.
    typing: Typing,
}

impl Console {
    /// Fetches the keys that the keyboard driver has. If the driver is not there,
    /// nothing is typed.
    fn take_keys(&mut self) {
        let Console {
            keyboard,
            output,
            typing,
        } = self;
        while let Ok(key) = keyboard.take_key() {
            if !key.found {
                break;
            }
            typing.key(key.key, key.down, &mut |bytes| output.show(bytes));
        }
    }
}

/// The requests of other programs. The code that receives them and calls these
/// functions is generated from the description of the interface. A function that
/// returns nothing is called again later, with the same values.
impl Service for Console {
    fn read(&mut self, _position: u64, wanted: u32) -> Option<ReadReply> {
        self.typing.read(wanted)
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
        self.typing.set_raw(raw);
        true
    }

    fn take(&mut self, wanted: u32) -> TakeReply {
        self.typing.take(wanted)
    }

    fn watch_interrupt(&mut self, watcher: Option<Handle>, bits: u64) -> bool {
        self.typing.watch_interrupt(watcher, bits)
    }

    fn notified(&mut self, bits: u64) {
        if bits & SCREEN_IS_NEW != 0 {
            self.output.connect();
        }
        if bits & NEW_KEYS != 0 {
            self.take_keys();
        }
    }

    fn asked_again(&mut self) {
        self.typing.asked_again();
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
        output: Output {
            display: display::Client::new(Channel::from(Handle::from_start(3))),
            screen: None,
        },
        typing: Typing::new(),
    };
    console.output.connect();
    println!("console: ready");
    // Keys that were typed before this start are waiting in the driver.
    console.take_keys();
    serve(&channel, &mut console)
}
