// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Shows the files of a directory in a window (D16). A click on a directory goes
//! into it, a click on ".." goes back up, and a click on a file opens it in the
//! editor.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use draw::{Area, FONT_HEIGHT, FONT_WIDTH};
use ui::{Action, Id, Ui};
use unix::eprintln;
use window::{Event, Window};

larix::main!(main);

const EDITOR: &str = "/bin/editor";
/// The size of the inside of the window, in characters.
const COLUMNS: u32 = 40;
const ROWS: u32 = 22;
/// The entry that leads to the directory above.
const UP: &str = "..";

struct Browser {
    window: Window,
    ui: Ui,
    path_label: Id,
    list: Id,
    /// The directory that the window shows, which ends with a slash.
    path: String,
    /// The names in it, as the list shows them.
    names: Vec<String>,
}

impl Browser {
    /// Reads the directory and shows its names, the directories with a slash at
    /// the end.
    fn read(&mut self) {
        let mut names = Vec::new();
        if self.path != "/" {
            names.push(String::from(UP));
        }
        match unix::list(&self.path) {
            Ok(mut directory) => {
                while let Ok(Some(name)) = directory.next_name() {
                    let name = name.as_str();
                    if name == "." || name == UP {
                        continue;
                    }
                    // What can be listed is a directory.
                    let child = format!("{}{name}", self.path);
                    let is_directory = unix::list(&child).and_then(|inner| inner.close()).is_ok();
                    names.push(format!("{name}{}", if is_directory { "/" } else { "" }));
                }
                let _ = directory.close();
            }
            Err(error) => eprintln!("browser: {}: {error}", self.path),
        }
        self.ui.set_text(self.path_label, &self.path);
        self.ui.set_entries(self.list, names.clone());
        self.names = names;
    }

    fn chosen(&mut self, number: usize) {
        let Some(name) = self.names.get(number).cloned() else {
            return;
        };
        if name == UP {
            // Without the slash at the end, and then without the last name.
            let above = self.path.trim_end_matches('/');
            let end = above.rfind('/').map_or(0, |at| at + 1);
            self.path.truncate(end);
            self.read();
        } else if name.ends_with('/') {
            self.path.push_str(&name);
            self.read();
        } else {
            let file = format!("{}{name}", self.path);
            let files = (unix::input(), unix::output(), unix::errors());
            let arguments = ["editor", file.as_str()];
            if let Err(error) = unix::start(EDITOR, &arguments, &files.0, &files.1, &files.2) {
                eprintln!("browser: {EDITOR}: {error}");
            }
        }
    }
}

fn run() -> Result<(), window::Error> {
    let service = unix::window_service();
    let window = Window::open(service, "Files", COLUMNS * FONT_WIDTH, ROWS * FONT_HEIGHT)?;
    let mut ui = Ui::new();
    let full = COLUMNS * FONT_WIDTH;
    let path_label = ui.label(Area::new(0, 0, full, FONT_HEIGHT), "");
    let rest = Area::new(0, FONT_HEIGHT as i32, full, (ROWS - 1) * FONT_HEIGHT);
    let list = ui.list(rest);
    let mut browser = Browser {
        window,
        ui,
        path_label,
        list,
        path: String::from("/"),
        names: Vec::new(),
    };
    browser.read();
    loop {
        browser.ui.draw(&mut browser.window)?;
        let event = browser.window.next_event()?;
        if event == Event::Close {
            return browser.window.close();
        }
        if let Some(Action::Chosen(_, number)) = browser.ui.event(event, &browser.window)? {
            browser.chosen(number);
        }
    }
}

fn main() {
    if let Err(error) = run() {
        eprintln!("browser: stopped, because {error}");
        larix::exit(1);
    }
}
