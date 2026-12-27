// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Changes a text file in a window (D16). The file is the first argument. The keys
//! type into the text, and the arrow keys and a click move the cursor. The buttons
//! do with the mouse what a person without a keyboard needs: "Paste" adds the text
//! that was copied last, in whichever window, and "Save" writes the file.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use draw::{Area, FONT_HEIGHT, FONT_WIDTH};
use larix::println;
use ui::{Action, Ui};
use unix::eprintln;
use window::{Event, Window};

larix::main!(main);

/// The size of the inside of the window, in characters.
const COLUMNS: u32 = 60;
const ROWS: u32 = 20;
/// The keys give this for Ctrl+V.
const PASTE_KEY: u16 = keys::V;

/// The numbers of the keys that paste, by the USB standard for keyboards.
mod keys {
    pub const V: u16 = 0x19;
    pub const LEFT_CONTROL: u16 = 0xe0;
}

/// Reads a whole file as text. What is not text becomes question marks.
fn read(path: &str) -> Result<String, unix::Error> {
    let mut file = unix::open(path, false)?;
    let mut bytes = Vec::new();
    let mut piece = [0; 1000];
    loop {
        let count = file.read(&mut piece)?;
        if count == 0 {
            break;
        }
        bytes.extend_from_slice(&piece[..count]);
    }
    file.close()?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Writes the text into the file, in place of what the file contains.
fn write(path: &str, text: &str) -> Result<(), unix::Error> {
    // A file is created only under a name that is free. Removing fails if there
    // is no such file yet, which is as good.
    let _ = unix::remove(path);
    let mut file = unix::create(path)?;
    file.write(text.as_bytes())?;
    file.close()
}

fn run(path: &str) -> Result<(), window::Error> {
    let service = unix::window_service();
    let mut window = Window::open(service, "Editor", COLUMNS * FONT_WIDTH, ROWS * FONT_HEIGHT)?;
    let mut ui = Ui::new();
    let cells = |column: u32, row: u32, columns: u32, rows: u32| {
        Area::new(
            (column * FONT_WIDTH) as i32,
            (row * FONT_HEIGHT) as i32,
            columns * FONT_WIDTH,
            rows * FONT_HEIGHT,
        )
    };
    let save = ui.button(cells(0, 0, 6, 1), "Save");
    let paste = ui.button(cells(7, 0, 7, 1), "Paste");
    let status = ui.label(cells(15, 0, COLUMNS - 15, 1), path);
    let text = ui.text_area(cells(0, 1, COLUMNS, ROWS - 1));
    match read(path) {
        Ok(content) => {
            ui.set_content(text, &content);
            println!("editor: opened {path} with {} bytes", content.len());
        }
        // A file that is not there yet is created when it is saved.
        Err(error) => ui.set_text(status, &format!("{path}: {error}")),
    }
    loop {
        ui.draw(&mut window)?;
        let event = window.next_event()?;
        if event == Event::Close {
            return window.close();
        }
        match ui.event(event, &window)? {
            Some(Action::Pressed(button)) if button == save => {
                let content = ui.content(text);
                match write(path, &content) {
                    Ok(()) => {
                        ui.set_text(status, &format!("{path}: saved"));
                        println!("editor: saved {path} with {} bytes", content.len());
                    }
                    Err(error) => ui.set_text(status, &format!("{path}: {error}")),
                }
            }
            // The button does what Ctrl+V does: the library gets these keys.
            Some(Action::Pressed(button)) if button == paste => {
                for (number, down) in [
                    (keys::LEFT_CONTROL, true),
                    (PASTE_KEY, true),
                    (PASTE_KEY, false),
                    (keys::LEFT_CONTROL, false),
                ] {
                    ui.event(Event::Key { number, down }, &window)?;
                }
            }
            _ => {}
        }
    }
}

fn main() {
    let Some(path) = larix::arguments().nth(1) else {
        eprintln!("usage: editor FILE");
        larix::exit(1);
    };
    if let Err(error) = run(path) {
        eprintln!("editor: stopped, because {error}");
        larix::exit(1);
    }
}
