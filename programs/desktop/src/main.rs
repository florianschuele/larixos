// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! The desktop (D16): a bar at the lower edge of the screen. It starts programs,
//! shows which windows there are and makes the one that is clicked the active one,
//! shows the date and the time, and switches the machine off.
//!
//! The supervisor gives the desktop a handle for the window service that no other
//! program has. Only with it, the window service makes a bar and tells about the
//! windows of other programs. The programs that the desktop starts get the handle
//! that every program gets.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

extern crate alloc;

use alloc::format;
use alloc::vec::Vec;
use core::time::Duration;

use draw::{Area, FONT_WIDTH};
use interfaces::clock;
use larix::{Channel, Handle, Message, println};
use ui::{Action, Id, Ui};
use unix::eprintln;
use window::{Event, Listed, Window};

larix::main!(main);

/// The places of the handles that only the desktop gets, behind those of every
/// program: the window service with the rights of the desktop, and the driver for
/// the clock chip.
const WINDOW_SERVICE: u64 = 8;
const CLOCK: u64 = 9;

const BAR_HEIGHT: u32 = 32;
/// The programs that the bar starts: what the button says, and the file.
const PROGRAMS: [(&str, &str); 3] = [
    ("Terminal", "/bin/terminal"),
    ("Files", "/bin/browser"),
    ("Processes", "/bin/processes"),
];
/// A longer title of a window is cut off in the bar.
const LONGEST_TITLE: usize = 16;
/// The room between two groups of buttons, and between two buttons, in pixels.
const WIDE_GAP: u32 = 3 * FONT_WIDTH;
const GAP: u32 = FONT_WIDTH;
/// As in "2030-01-02 03:04".
const TIME_LENGTH: u32 = 16;

/// The bit of the notification that something has happened to the bar.
const BAR_EVENT: u64 = 1;
/// The time is looked at this often.
const TIME_BETWEEN_LOOKS: Duration = Duration::from_secs(1);

/// What a button of the bar does.
enum Button {
    Start(&'static str),
    Raise(u64),
    Off,
}

struct Desktop {
    bar: Window,
    ui: Ui,
    buttons: Vec<(Id, Button)>,
    time: Id,
    clock: clock::Client,
    /// The windows of other programs, as the bar shows them.
    windows: Vec<Listed>,
}

/// How wide a button with this text is.
fn width_of(text: &str) -> u32 {
    (text.chars().count() as u32 + 2) * FONT_WIDTH
}

impl Desktop {
    /// Asks the window service which windows there are.
    fn list_windows(&mut self) -> Result<(), window::Error> {
        self.windows.clear();
        let mut number = 0;
        while let Some(listed) = self.bar.window_after(number)? {
            number = listed.number;
            self.windows.push(listed);
        }
        Ok(())
    }

    /// Arranges the bar: the programs to start on the left, then the windows, and
    /// the time and the switch on the right.
    fn arrange(&mut self) {
        let mut ui = Ui::new();
        let mut buttons = Vec::new();
        let full = self.bar.picture().width();
        let mut left = 0;
        let mut add = |ui: &mut Ui, left: &mut u32, text: &str, button: Button, marked: bool| {
            let width = width_of(text);
            let id = ui.button(Area::new(*left as i32, 0, width, BAR_HEIGHT), text);
            ui.mark(id, marked);
            buttons.push((id, button));
            *left += width + GAP;
        };
        for (text, path) in PROGRAMS {
            add(&mut ui, &mut left, text, Button::Start(path), false);
        }
        left += WIDE_GAP;
        for listed in &self.windows {
            let end = listed
                .title
                .char_indices()
                .nth(LONGEST_TITLE)
                .map_or(listed.title.len(), |(at, _)| at);
            let button = Button::Raise(listed.number);
            add(
                &mut ui,
                &mut left,
                &listed.title[..end],
                button,
                listed.active,
            );
        }
        let mut left = full.saturating_sub(width_of("Off"));
        add(&mut ui, &mut left, "Off", Button::Off, false);
        let time_width = TIME_LENGTH * FONT_WIDTH;
        let time_left = full.saturating_sub(width_of("Off") + WIDE_GAP + time_width);
        let down = (BAR_HEIGHT - draw::FONT_HEIGHT) / 2;
        let area = Area::new(time_left as i32, down as i32, time_width, draw::FONT_HEIGHT);
        self.time = ui.label(area, "");
        self.ui = ui;
        self.buttons = buttons;
    }

    /// Shows the date and the time, if the clock chip tells them.
    fn show_time(&mut self) {
        let Ok(now) = self.clock.now() else {
            return;
        };
        if !now.done {
            return;
        }
        let text = format!(
            "{}-{:02}-{:02} {:02}:{:02}",
            now.year, now.month, now.day, now.hour, now.minute
        );
        if self.ui.text(self.time) != text {
            self.ui.set_text(self.time, &text);
        }
    }

    fn pressed(&mut self, id: Id) -> Result<(), window::Error> {
        let Some((_, button)) = self.buttons.iter().find(|(button, _)| *button == id) else {
            return Ok(());
        };
        match button {
            Button::Start(path) => {
                let name = path.rsplit('/').next().unwrap_or(path);
                // The program writes where the desktop writes: to the console of
                // the system. It runs on when the desktop does not wait for it.
                let files = (unix::input(), unix::output(), unix::errors());
                if let Err(error) = unix::start(path, &[name], &files.0, &files.1, &files.2) {
                    eprintln!("desktop: {path}: {error}");
                }
            }
            Button::Raise(number) => {
                self.bar.raise(*number)?;
            }
            Button::Off => {
                println!("desktop: switching the machine off");
                if let Err(error) = unix::shut_down() {
                    eprintln!("desktop: the machine stays on: {error}");
                }
            }
        }
        Ok(())
    }

    /// Takes everything that has happened to the bar, and shows what has changed.
    fn look(&mut self) -> Result<(), window::Error> {
        let mut arrange = false;
        while let Some(event) = self.bar.take_event()? {
            // A bar that is new is arranged for the windows that there are now.
            arrange |= matches!(event, Event::Windows | Event::DrawAgain);
            if let Some(Action::Pressed(id)) = self.ui.event(event, &self.bar)? {
                self.pressed(id)?;
            }
        }
        if arrange {
            self.list_windows()?;
            self.arrange();
        }
        self.show_time();
        self.ui.draw(&mut self.bar)
    }
}

fn run() -> Result<(), window::Error> {
    let service = Channel::from(Handle::from_start(WINDOW_SERVICE));
    let mut bar = Window::open_bar(service, BAR_HEIGHT)?;
    let events = Channel::create()?;
    bar.watch(&events, BAR_EVENT)?;
    let mut ui = Ui::new();
    let time = ui.label(Area::new(0, 0, 0, 0), "");
    let mut desktop = Desktop {
        bar,
        ui,
        buttons: Vec::new(),
        time,
        clock: clock::Client::new(Channel::from(Handle::from_start(CLOCK))),
        windows: Vec::new(),
    };
    desktop.list_windows()?;
    desktop.arrange();
    desktop.look()?;
    println!("desktop: ready");
    let mut message = Message::new();
    loop {
        // A notification, or nothing for a while: both are a reason to look.
        let _ = events.receive(&mut message, Some(TIME_BETWEEN_LOOKS));
        desktop.look()?;
    }
}

fn main() {
    if let Err(error) = run() {
        eprintln!("desktop: stopped, because {error}");
        larix::exit(1);
    }
}
