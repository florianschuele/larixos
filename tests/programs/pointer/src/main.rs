// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Moves a small square over the screen with the mouse, and says where it is when
//! a button goes down. It draws into the memory of the screen directly, beside the
//! console: the window service will do this properly.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use core::time::Duration;

use draw::{Area, Color, Picture};
use interfaces::{display, mouse};
use larix::{Channel, Handle, Memory, ScreenLayout, println};

larix::main!(main);

const SIZE: u32 = 8;
const COLOR: Color = Color::new(255, 160, 0);
const TIME_BETWEEN: Duration = Duration::from_millis(10);

/// The screen from its driver, ready for drawing.
fn screen(display: &display::Client) -> Option<Picture> {
    let layout = display.layout().ok()?;
    let memory = Memory::from(display.screen().ok()??);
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

fn main() {
    let display = display::Client::new(Channel::from(Handle::from_start(1)));
    let mouse = mouse::Client::new(Channel::from(Handle::from_start(2)));
    let Some(mut picture) = screen(&display) else {
        println!("pointer: there is no screen");
        return;
    };
    let (mut x, mut y) = (picture.width() / 2, picture.height() / 2);
    // What the square covers, to put it back when the square moves on.
    let mut covered = [0; (SIZE * SIZE) as usize];
    picture.copy_out(x, y, SIZE, &mut covered);
    picture.fill(Area::new(x as i32, y as i32, SIZE, SIZE), COLOR);
    println!("pointer: at {x}, {y}");

    let mut buttons = 0;
    loop {
        let movement = match mouse.take() {
            Ok(movement) if movement.found => movement,
            Ok(_) => {
                larix::sleep(TIME_BETWEEN);
                continue;
            }
            Err(error) => {
                println!("pointer: stopped, because {error}");
                larix::exit(1);
            }
        };
        let moved = |place: u32, way: i32, most: u32| {
            (i64::from(place) + i64::from(way)).clamp(0, i64::from(most - SIZE)) as u32
        };
        picture.copy_in(x, y, SIZE, &covered);
        x = moved(x, movement.right, picture.width());
        y = moved(y, movement.down, picture.height());
        picture.copy_out(x, y, SIZE, &mut covered);
        picture.fill(Area::new(x as i32, y as i32, SIZE, SIZE), COLOR);
        if movement.buttons & !buttons != 0 {
            println!("pointer: pressed at {x}, {y}");
        }
        buttons = movement.buttons;
    }
}
