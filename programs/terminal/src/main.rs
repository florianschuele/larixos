// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! A terminal: a window with text in it, which is a console for the shell that it
//! starts (D16).
//!
//! The terminal offers the interface of the console in a channel of its own. The
//! shell, and every program that the shell starts, gets this channel as its input
//! and its output, and cannot tell it from the console of the system. What they
//! write appears in the window. What is typed while the window is the active one
//! goes to them, by the rules of the library `text`: whole lines that can still be
//! corrected, Ctrl+D for the end of the input, and Ctrl+C, which stops the programs
//! of this terminal only.
//!
//! The mouse selects text: from where its left button goes down to where it comes
//! up. That text is copied, for this and for every other window. Ctrl+V types the
//! text that was copied last.
//!
//! Any number of terminals can run. Each one ends when its shell ends or when its
//! window is closed.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

extern crate alloc;

use alloc::string::String;

use core::time::Duration;

use draw::{FONT_HEIGHT, FONT_WIDTH};
use interfaces::console::{ReadReply, Service, TakeReply, serve};
use keymap::{Keyboard, Layout};
use larix::{Channel, Handle, Process, Rights, println};
use text::{TextScreen, Typing};
use unix::{File, eprintln};
use window::{Event, Window};

larix::main!(main);

const TITLE: &str = "Terminal";
const SHELL: &str = "/bin/shell";
/// The size of a new terminal, in characters.
const COLUMNS: u32 = 80;
const ROWS: u32 = 25;

const LARGEST_PIECE: usize = 1000;

/// What the keys give for Ctrl+V.
const PASTE: char = '\x16';
const LEFT_BUTTON: u32 = 1;

/// The bits of the notifications: something has happened to the window, and the
/// shell has ended.
const WINDOW_EVENT: u64 = 1;
const SHELL_ENDED: u64 = 2;

/// No notification tells that the window service has started again and has
/// forgotten the window. So the terminal asks this often, and creates its window
/// again if it has to.
const TIME_BETWEEN_LOOKS: Duration = Duration::from_millis(500);

struct Terminal {
    window: Window,
    /// The text in the window.
    screen: TextScreen,
    /// Turns the keys into characters.
    keys: Keyboard,
    /// The rules for what is typed and what programs read of it.
    typing: Typing,
    /// Where the left button of the mouse went down, while it is held.
    held_at: Option<(i32, i32)>,
    shell: Process,
    stopped: bool,
}

impl Terminal {
    /// Lets the screen show what has changed in the window.
    fn show(&mut self) {
        let changed = self.screen.take_changed();
        if !changed.is_empty() {
            // If the window service is not there, the window is drawn again later.
            let _ = self.window.show_part(changed);
        }
    }

    /// Takes everything that has happened to the window.
    fn take_events(&mut self) {
        loop {
            let event = match self.window.take_event() {
                Ok(Some(event)) => event,
                Ok(None) => break,
                Err(error) => {
                    eprintln!("terminal: {error}");
                    self.stopped = true;
                    break;
                }
            };
            let Terminal {
                window,
                screen,
                keys,
                typing,
                held_at,
                ..
            } = self;
            match event {
                Event::Key { number, down } => {
                    let Some(character) = keys.press(number, down) else {
                        continue;
                    };
                    // What is pasted counts as typed, character by character.
                    let pasted = match character {
                        PASTE => window.paste().unwrap_or_default(),
                        character => String::from(character),
                    };
                    let picture = window.picture();
                    for character in pasted.chars().filter(|&character| character != PASTE) {
                        typing.typed(character, &mut |bytes| {
                            for byte in bytes {
                                screen.put(picture, *byte);
                            }
                        });
                    }
                }
                Event::Mouse { x, y, buttons } => {
                    let down = buttons & LEFT_BUTTON != 0;
                    match (*held_at, down) {
                        (None, true) => {
                            *held_at = Some((x, y));
                            screen.unselect(window.picture());
                        }
                        (Some(from), true) => screen.select(window.picture(), from, (x, y)),
                        (Some(from), false) => {
                            *held_at = None;
                            // A click without a movement selects nothing.
                            if from != (x, y) {
                                screen.select(window.picture(), from, (x, y));
                                let _ = window.copy(&screen.selected_text());
                            }
                        }
                        (None, false) => {}
                    }
                }
                // The window is new or has another size. The text stays.
                Event::DrawAgain => screen.draw_again(window.picture()),
                Event::Close => self.stopped = true,
                Event::Active(_) | Event::Windows => {}
            }
        }
        self.show();
    }
}

/// The requests of the shell and of the programs that it starts. The code that
/// receives them and calls these functions is generated from the description of the
/// interface. A function that returns nothing is called again later, with the same
/// values.
impl Service for Terminal {
    fn read(&mut self, _position: u64, wanted: u32) -> Option<ReadReply> {
        self.typing.read(wanted)
    }

    fn close(&mut self) {}

    fn write(&mut self, _position: u64, count: u32, data: [u8; LARGEST_PIECE]) -> bool {
        let Some(data) = data.get(..count as usize) else {
            return false;
        };
        let picture = self.window.picture();
        for byte in data {
            self.screen.put(picture, *byte);
        }
        self.show();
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
        if bits & WINDOW_EVENT != 0 {
            self.take_events();
        }
        if bits & SHELL_ENDED != 0 {
            self.stopped = true;
        }
    }

    fn asked_again(&mut self) {
        self.typing.asked_again();
    }

    fn stopped(&self) -> bool {
        self.stopped
    }

    fn longest_wait(&self) -> Option<Duration> {
        Some(TIME_BETWEEN_LOOKS)
    }

    fn nothing_arrived(&mut self) {
        self.take_events();
    }
}

fn run() -> Result<(), &'static str> {
    let channel = Channel::create().map_err(|_| "there is no channel for it")?;
    let mut window = Window::open(
        unix::window_service(),
        TITLE,
        COLUMNS * FONT_WIDTH,
        ROWS * FONT_HEIGHT,
    )
    .map_err(|_| "the window service gives it no window")?;
    window
        .watch(&channel, WINDOW_EVENT)
        .map_err(|_| "the window service tells it nothing")?;
    let mut screen = TextScreen::new(window.picture());
    screen.draw_again(window.picture());

    // The shell gets the channel of the terminal as its input, its output and its
    // place for errors.
    let console = channel
        .handle()
        .copy(Rights::CALL | Rights::GIVE)
        .map(File::from_handle)
        .map_err(|_| "there is no handle for the shell")?;
    let shell = unix::start(SHELL, &["shell"], &console, &console, &console)
        .map_err(|_| "the shell does not start")?;
    shell
        .watch(&channel, SHELL_ENDED)
        .map_err(|_| "nobody tells it when the shell ends")?;

    let mut terminal = Terminal {
        window,
        screen,
        keys: Keyboard::new(Layout::US),
        typing: Typing::new(),
        held_at: None,
        shell,
        stopped: false,
    };
    terminal.show();
    println!("terminal: ready");
    let served = serve(&channel, &mut terminal);
    // A shell that still runs ends with its terminal. The programs that it has
    // started lose their input and their output, and end when they use them.
    let _ = terminal.shell.end();
    let _ = terminal.window.close();
    served.map_err(|_| "it cannot receive requests any more")
}

fn main() {
    if let Err(reason) = run() {
        eprintln!("terminal: stopped, because {reason}");
        larix::exit(1);
    }
}
