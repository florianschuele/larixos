// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! A window with a field for text, a button and a list, made with the library
//! `ui`. Enter in the field or a click on the button adds the text of the field to
//! the list. The program says what happens, so that a test can follow.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

extern crate alloc;

use alloc::string::String;
use core::time::Duration;

use draw::{Area, FONT_HEIGHT, FONT_WIDTH};
use larix::{Channel, Handle, println};
use ui::{Action, Ui};
use window::{Event, Window};

larix::main!(main);

/// The size of the inside of the window, in characters.
const COLUMNS: u32 = 30;
const ROWS: u32 = 10;

/// The terminal of the test opens its window first, so that the test knows where
/// each window is.
const PAUSE: Duration = Duration::from_secs(3);

/// An area that is given in characters.
fn cells(column: u32, row: u32, columns: u32, rows: u32) -> Area {
    Area::new(
        (column * FONT_WIDTH) as i32,
        (row * FONT_HEIGHT) as i32,
        columns * FONT_WIDTH,
        rows * FONT_HEIGHT,
    )
}

fn run() -> Result<(), window::Error> {
    let service = Channel::from(Handle::from_start(1));
    let mut window = Window::open(service, "Form", COLUMNS * FONT_WIDTH, ROWS * FONT_HEIGHT)?;
    let mut ui = Ui::new();
    let field = ui.field(cells(0, 0, COLUMNS, 1));
    let add = ui.button(cells(0, 2, 5, 1), "Add");
    ui.label(cells(6, 2, COLUMNS - 6, 1), "or Enter");
    let list = ui.list(cells(0, 4, COLUMNS, ROWS - 4));
    ui.draw(&mut window)?;
    println!("form: ready");
    loop {
        let event = window.next_event()?;
        if event == Event::Close {
            println!("form: closes its window");
            return window.close();
        }
        match ui.event(event, &window)? {
            Some(Action::Entered(part) | Action::Pressed(part)) if part == field || part == add => {
                let text = String::from(ui.text(field));
                if !text.is_empty() {
                    ui.add_entry(list, &text);
                    ui.set_text(field, "");
                    println!("form: added {text}");
                }
            }
            Some(Action::Chosen(_, number)) => {
                println!("form: chose {}", ui.entry(list, number).unwrap_or(""));
            }
            _ => {}
        }
        ui.draw(&mut window)?;
    }
}

fn main() {
    larix::sleep(PAUSE);
    if let Err(error) = run() {
        println!("form: WRONG RESULT: {error}");
    }
}
