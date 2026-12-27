// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Windows for programs (D16). A window is a picture that the program draws into,
//! with the library `draw`. The window service shows it on the screen, among the
//! windows of other programs, and tells the program what happens to it.
//!
//! When the window service has started again after a failure, it knows no windows
//! any more. This library then creates the window again, and tells the program to
//! draw it again. The program keeps running, and so does everything it knows.

#![no_std]
#![forbid(unsafe_code)]

use draw::{Area, Picture, plain_layout};
use interfaces::windows::Client;
use larix::protocol::{CallError, Text};
use larix::{Channel, Memory};

/// Why something with a window did not work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// The request did not reach the window service, or its reply did not come back.
    Service(CallError),
    /// The window service has refused the request, for example because there are
    /// too many windows.
    Refused,
}

impl From<CallError> for Error {
    fn from(error: CallError) -> Error {
        Error::Service(error)
    }
}

impl From<larix::Error> for Error {
    fn from(error: larix::Error) -> Error {
        Error::Service(CallError::Kernel(error))
    }
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        match self {
            Error::Service(error) => error.fmt(f),
            Error::Refused => f.write_str("the window service has refused the request"),
        }
    }
}

/// What happens to a window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// A key went down or came up while the window was the active one. The number
    /// is the one of the library `keymap`.
    Key {
        /// Which key.
        number: u16,
        /// Whether it went down.
        down: bool,
    },
    /// The mouse is at this place of the inside of the window, counted from its
    /// upper left corner, with these buttons held down.
    Mouse {
        /// Pixels from the left.
        x: i32,
        /// Pixels from the top.
        y: i32,
        /// Bit 0 for the left button, bit 1 for the right one.
        buttons: u32,
    },
    /// The person wants to close the window.
    Close,
    /// The window has become the active one, or is no more.
    Active(bool),
    /// The window is new and empty, or has another size: the program has to draw
    /// all of it again, as large as its picture is now.
    DrawAgain,
}

/// A window on the screen.
#[derive(Debug)]
pub struct Window {
    service: Client,
    window: Client,
    picture: Picture,
    title: Text<64>,
    width: u32,
    height: u32,
}

/// Asks the service for a window. Returns the handle for it and its picture.
fn create(
    service: &Client,
    title: Text<64>,
    width: u32,
    height: u32,
) -> Result<(Client, Picture), Error> {
    let reply = service.create(width, height, title)?;
    let (Some(window), Some(pixels)) = (reply.window, reply.pixels) else {
        return Err(Error::Refused);
    };
    if !reply.done {
        return Err(Error::Refused);
    }
    let picture = Picture::new(&Memory::from(pixels), plain_layout(width, height))?;
    Ok((Client::new(Channel::from(window)), picture))
}

impl Window {
    /// Opens a window with a title, whose inside has this size in pixels. The
    /// channel leads to the window service.
    pub fn open(service: Channel, title: &str, width: u32, height: u32) -> Result<Window, Error> {
        let service = Client::new(service);
        let title = Text::new(title).ok_or(Error::Refused)?;
        let (window, picture) = create(&service, title, width, height)?;
        Ok(Window {
            service,
            window,
            picture,
            title,
            width,
            height,
        })
    }

    /// The inside of the window, to draw into. What is drawn appears on the screen
    /// with [`show`](Window::show).
    pub fn picture(&mut self) -> &mut Picture {
        &mut self.picture
    }

    /// Lets the screen show what was drawn in a part of the window.
    pub fn show_part(&mut self, area: Area) -> Result<(), Error> {
        let area = self.picture.area().common(&area);
        // A service that has started again knows no such window. The next event
        // tells the program to draw again.
        self.window
            .changed(area.left as u32, area.top as u32, area.width, area.height)?;
        Ok(())
    }

    /// Lets the screen show everything that was drawn.
    pub fn show(&mut self) -> Result<(), Error> {
        self.show_part(self.picture.area())
    }

    /// Waits for the next thing that happens to the window.
    pub fn next_event(&mut self) -> Result<Event, Error> {
        loop {
            let reply = self.window.next_event()?;
            if !reply.done {
                // The window service has started again and has forgotten the window.
                let (window, picture) = create(&self.service, self.title, self.width, self.height)?;
                self.window = window;
                self.picture = picture;
                return Ok(Event::DrawAgain);
            }
            match reply.kind {
                1 => {
                    return Ok(Event::Key {
                        number: reply.a as u16,
                        down: reply.b != 0,
                    });
                }
                2 => {
                    return Ok(Event::Mouse {
                        x: reply.a,
                        y: reply.b,
                        buttons: reply.c,
                    });
                }
                3 => return Ok(Event::Close),
                4 => return Ok(Event::Active(reply.a != 0)),
                5 => {
                    let (Ok(width), Ok(height)) = (u32::try_from(reply.a), u32::try_from(reply.b))
                    else {
                        continue;
                    };
                    if self.resize(width, height)? {
                        return Ok(Event::DrawAgain);
                    }
                }
                // A newer service can know more than this library.
                _ => {}
            }
        }
    }

    /// Gives the inside of the window another size. Returns whether the window
    /// service has agreed. The picture then has the new size, with the old content
    /// in its upper left corner, and the screen shows it after the next
    /// [`show`](Window::show).
    pub fn resize(&mut self, width: u32, height: u32) -> Result<bool, Error> {
        let reply = self.window.resize(width, height)?;
        let (true, Some(pixels)) = (reply.done, reply.pixels) else {
            return Ok(false);
        };
        self.picture = Picture::new(&Memory::from(pixels), plain_layout(width, height))?;
        self.width = width;
        self.height = height;
        Ok(true)
    }

    /// Removes the window from the screen.
    pub fn close(self) -> Result<(), Error> {
        Ok(self.window.close()?)
    }
}
