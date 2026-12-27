// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Lists the processes in a window, again and again (D16). A click chooses one,
//! and the button ends it.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::time::Duration;

use draw::{Area, FONT_HEIGHT, FONT_WIDTH};
use ui::{Action, Ui};
use unix::eprintln;
use window::{Event, Window};

larix::main!(main);

/// The size of the inside of the window, in characters.
const COLUMNS: u32 = 44;
const ROWS: u32 = 26;
const TIME_BETWEEN_LOOKS: Duration = Duration::from_secs(2);

/// Asks for all processes: their numbers, and a line of text for each one.
fn list() -> (Vec<u64>, Vec<String>) {
    let (mut numbers, mut lines) = (Vec::new(), Vec::new());
    let mut after = 0;
    while let Ok(Some(process)) = unix::process_after(after) {
        after = process.number;
        numbers.push(process.number);
        lines.push(format!(
            "{:>4} {:>4} {:>7} K  {}",
            process.number,
            process.priority,
            process.memory / 1024,
            process.name.as_str()
        ));
    }
    (numbers, lines)
}

fn run() -> Result<(), window::Error> {
    let service = unix::window_service();
    let mut window = Window::open(
        service,
        "Processes",
        COLUMNS * FONT_WIDTH,
        ROWS * FONT_HEIGHT,
    )?;
    let mut ui = Ui::new();
    let full = COLUMNS * FONT_WIDTH;
    let end = ui.button(Area::new(0, 0, 5 * FONT_WIDTH, FONT_HEIGHT), "End");
    let head = Area::new(0, FONT_HEIGHT as i32, full, FONT_HEIGHT);
    let head = ui.label(
        head,
        &format!("{:>4} {:>4} {:>9}  NAME", "ID", "PRIO", "MEMORY"),
    );
    let rest = Area::new(0, 2 * FONT_HEIGHT as i32, full, (ROWS - 2) * FONT_HEIGHT);
    let processes = ui.list(rest);
    // The numbers stand in columns.
    ui.keep_columns(head);
    ui.keep_columns(processes);
    let mut numbers;
    loop {
        let lines;
        (numbers, lines) = list();
        ui.set_entries(processes, lines);
        ui.draw(&mut window)?;
        let Some(event) = window.next_event_within(TIME_BETWEEN_LOOKS)? else {
            continue;
        };
        if event == Event::Close {
            return window.close();
        }
        if let Some(Action::Pressed(button)) = ui.event(event, &window)?
            && button == end
            && let Some(number) = ui.chosen(processes).and_then(|chosen| numbers.get(chosen))
            && let Err(error) = unix::end_process(*number)
        {
            eprintln!("processes: {error}");
        }
    }
}

fn main() {
    if let Err(error) = run() {
        eprintln!("processes: stopped, because {error}");
        larix::exit(1);
    }
}
