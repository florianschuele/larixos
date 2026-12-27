// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! The driver for the screen as the boot loader has set it up (D16). The screen is
//! memory with 32 bits for each pixel. The supervisor takes it from the kernel and
//! gives it to this driver, together with its layout as arguments.
//!
//! The driver does not draw. It hands the memory of the screen to whoever shows
//! something, which is the console for now and will be the window service. A driver
//! for a real graphics card can take its place behind the same interface.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use interfaces::display::{LayoutReply, Service, serve};
use larix::{Channel, Error, Handle, Memory, Rights, ScreenLayout, println};

larix::main!(main);

/// The bit of the notification that tells another program that the screen is new
/// and empty.
const SCREEN_IS_NEW: u64 = 2;

struct Display {
    screen: Memory,
    layout: ScreenLayout,
}

impl Service for Display {
    fn layout(&mut self) -> LayoutReply {
        LayoutReply {
            width: self.layout.width,
            height: self.layout.height,
            stride: self.layout.stride,
            red_shift: self.layout.red_shift,
            green_shift: self.layout.green_shift,
            blue_shift: self.layout.blue_shift,
        }
    }

    fn screen(&mut self) -> Option<Handle> {
        // Only a handle that may be given away can go into a message. The receiver
        // gets one for reading and writing.
        let rights = Rights::READ | Rights::WRITE | Rights::GIVE;
        self.screen.handle().copy(rights).ok()
    }
}

/// The layout of the screen, from the arguments that the supervisor has given: the
/// name of this program, and then six numbers.
fn layout() -> Option<ScreenLayout> {
    let mut numbers = larix::arguments()
        .skip(1)
        .map(|text| text.parse::<u32>().ok());
    let mut next = || numbers.next().flatten();
    Some(ScreenLayout {
        width: next()?,
        height: next()?,
        stride: next()?,
        red_shift: next()? as u8,
        green_shift: next()? as u8,
        blue_shift: next()? as u8,
    })
}

fn main() {
    if let Err(error) = run() {
        println!("display: stopped, because {error}");
        larix::exit(1);
    }
}

fn run() -> Result<(), Error> {
    let channel = Channel::from(Handle::from_start(1));
    // The program that draws. The supervisor decides whether there is one. Without
    // it, the notification fails and nothing happens.
    let watcher = Channel::from(Handle::from_start(2));
    let Some(layout) = layout() else {
        println!("display: the layout of the screen is missing");
        return Err(Error::Unknown);
    };
    let mut display = Display {
        screen: Memory::from(Handle::from_start(3)),
        layout,
    };

    // A driver that takes over a screen starts with an empty one, whatever was on
    // it. Whoever draws has to draw again.
    {
        let mut pixels = display.screen.map_writable(layout.size())?;
        for pixel in 0..layout.size() / 4 {
            pixels.write(pixel, 0);
        }
    }
    println!("display: {} x {} pixels", layout.width, layout.height);
    let _ = watcher.notify(SCREEN_IS_NEW);
    serve(&channel, &mut display)
}
