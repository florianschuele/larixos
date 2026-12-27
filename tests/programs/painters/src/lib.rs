// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! A program with a window in one colour. It says what happens to its window, so
//! that a test can see which of two such programs gets a key or a click.

#![no_std]
#![forbid(unsafe_code)]

use core::time::Duration;

use draw::Color;
use larix::{Channel, Handle, println};
use window::{Event, Window};

const WIDTH: u32 = 200;
const HEIGHT: u32 = 112;

fn draw(window: &mut Window, color: Color) -> Result<(), window::Error> {
    let picture = window.picture();
    picture.fill(picture.area(), color);
    picture.text(16, 48, "drawn by its program", Color::WHITE, color);
    window.show()
}

fn run(name: &str, title: &str, color: Color) -> Result<(), window::Error> {
    let service = Channel::from(Handle::from_start(1));
    let mut window = Window::open(service, title, WIDTH, HEIGHT)?;
    draw(&mut window, color)?;
    println!("{name}: has a window");
    loop {
        match window.next_event()? {
            Event::Key { number, down: true } => println!("{name}: key {number}"),
            Event::Mouse { x, y, buttons } if buttons != 0 => {
                println!("{name}: button at {x}, {y}");
            }
            Event::Close => {
                println!("{name}: closes its window");
                return window.close();
            }
            Event::Active(true) => println!("{name}: is active"),
            Event::DrawAgain => {
                draw(&mut window, color)?;
                println!("{name}: drew again");
            }
            _ => {}
        }
    }
}

/// Opens a window after a pause, and reports what happens to it until it is closed.
pub fn paint(name: &str, title: &str, color: Color, pause: Duration) {
    larix::sleep(pause);
    if let Err(error) = run(name, title, color) {
        println!("{name}: WRONG RESULT: {error}");
    }
}
