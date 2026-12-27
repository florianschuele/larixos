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

extern crate alloc;

use alloc::string::String;
use core::time::Duration;

use draw::{Area, Picture, plain_layout};
use interfaces::windows::Client;
use larix::protocol::{CallError, Text};
use larix::{Channel, Memory, Message, Rights};

/// The bit of the notifications into the channel of this library.
const OWN_BITS: u64 = 1;

/// The longest text that can be copied from one window to another.
const LARGEST_TEXT: usize = 1000;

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
    /// Only for the bar of the desktop: there are other windows than before, or
    /// another one is the active one.
    Windows,
}

/// A window as the desktop sees it in the list of all windows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    /// Stands for the window, see [`Window::raise`].
    pub number: u64,
    /// What its title bar says.
    pub title: String,
    /// Whether it is the active one.
    pub active: bool,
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
    /// Where the notifications about the window go, and with which bits. A program
    /// that has not asked for them gets none: the channel is then one that nobody
    /// reads, with no bits. The window service still learns from it that the
    /// program has ended, because a notification into its channel then fails, and
    /// removes the window.
    watcher: (Channel, u64),
    /// Whether that channel is the one of this library, in which it can wait.
    own_watcher: bool,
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
        Window::open_with(Client::new(service), title, width, height)
    }

    /// For the desktop, whose handle for the window service makes bars: opens a
    /// bar of this height, which is as wide as the screen and lies at its lower
    /// edge.
    pub fn open_bar(service: Channel, height: u32) -> Result<Window, Error> {
        let service = Client::new(service);
        let width = service.screen_size()?.width;
        Window::open_with(service, "", width, height)
    }

    fn open_with(service: Client, title: &str, width: u32, height: u32) -> Result<Window, Error> {
        let title = Text::new(title).ok_or(Error::Refused)?;
        let (window, picture) = create(&service, title, width, height)?;
        let window = Window {
            service,
            window,
            picture,
            title,
            width,
            height,
            watcher: (Channel::create()?, OWN_BITS),
            own_watcher: true,
        };
        window.tell_watcher()?;
        Ok(window)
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

    /// The window service has started again and has forgotten the window: creates
    /// it again, and asks again for the notifications.
    fn create_again(&mut self) -> Result<Event, Error> {
        let (window, picture) = create(&self.service, self.title, self.width, self.height)?;
        self.window = window;
        self.picture = picture;
        self.tell_watcher()?;
        Ok(Event::DrawAgain)
    }

    /// Tells the window service where the notifications about the window go.
    fn tell_watcher(&self) -> Result<(), Error> {
        let (watcher, bits) = &self.watcher;
        let rights = Rights::NOTIFY | Rights::GIVE;
        self.window
            .watch(Some(watcher.handle().copy(rights)?), *bits)?;
        Ok(())
    }

    /// Turns what the service tells into an event. Returns `None` for what is not
    /// for the program.
    fn event(&mut self, kind: u8, a: i32, b: i32, c: u32) -> Result<Option<Event>, Error> {
        Ok(match kind {
            1 => Some(Event::Key {
                number: a as u16,
                down: b != 0,
            }),
            2 => Some(Event::Mouse {
                x: a,
                y: b,
                buttons: c,
            }),
            3 => Some(Event::Close),
            4 => Some(Event::Active(a != 0)),
            5 => {
                let (Ok(width), Ok(height)) = (u32::try_from(a), u32::try_from(b)) else {
                    return Ok(None);
                };
                self.resize(width, height)?.then_some(Event::DrawAgain)
            }
            6 => Some(Event::Windows),
            // A newer service can know more than this library.
            _ => None,
        })
    }

    /// Waits for the next thing that happens to the window.
    pub fn next_event(&mut self) -> Result<Event, Error> {
        loop {
            let reply = self.window.next_event()?;
            if !reply.done {
                return self.create_again();
            }
            if let Some(event) = self.event(reply.kind, reply.a, reply.b, reply.c)? {
                return Ok(event);
            }
        }
    }

    /// Asks for a notification with these bits into a channel whenever something
    /// happens to the window. For a program that cannot wait in
    /// [`next_event`](Window::next_event), because it receives messages of others
    /// in this channel. It then fetches what has happened with
    /// [`take_event`](Window::take_event).
    pub fn watch(&mut self, channel: &Channel, bits: u64) -> Result<(), Error> {
        let rights = Rights::NOTIFY | Rights::GIVE;
        self.watcher = (Channel::from(channel.handle().copy(rights)?), bits);
        self.own_watcher = false;
        // A service that has started again is told when the window is created
        // again.
        self.tell_watcher()
    }

    /// Waits for the next thing that happens to the window, but not longer than
    /// this. Returns `None` if nothing has happened in that time. For a program that
    /// shows something that changes by itself, such as a time.
    ///
    /// Not for a program that has asked for the notifications itself, with
    /// [`watch`](Window::watch): it gets `None` at once.
    pub fn next_event_within(&mut self, limit: Duration) -> Result<Option<Event>, Error> {
        let until = larix::now() + limit;
        loop {
            if let Some(event) = self.take_event()? {
                return Ok(Some(event));
            }
            let left = until.saturating_sub(larix::now());
            if left.is_zero() || !self.own_watcher {
                return Ok(None);
            }
            // A notification, or the end of the time: both lead to another look.
            let mut message = Message::new();
            let _ = self.watcher.0.receive(&mut message, Some(left));
        }
    }

    /// Returns the next thing that has happened to the window, or `None` if there
    /// is nothing. It never waits.
    ///
    /// No notification tells that the window service has started again. A program
    /// that only waits for notifications calls this from time to time, so that
    /// its window comes back.
    pub fn take_event(&mut self) -> Result<Option<Event>, Error> {
        loop {
            let reply = self.window.take_event()?;
            if !reply.done {
                return self.create_again().map(Some);
            }
            if reply.kind == 0 {
                return Ok(None);
            }
            if let Some(event) = self.event(reply.kind, reply.a, reply.b, reply.c)? {
                return Ok(Some(event));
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

    /// For the desktop, whose window is a bar: returns the first of the other
    /// windows whose number is larger than this one, or `None` after the last one.
    /// With 0, that is the first window of all.
    pub fn window_after(&self, number: u64) -> Result<Option<Listed>, Error> {
        let reply = self.service.window_after(number)?;
        if !reply.done {
            return Err(Error::Refused);
        }
        Ok(reply.found.then(|| Listed {
            number: reply.number,
            title: String::from(reply.title.as_str()),
            active: reply.active,
        }))
    }

    /// For the desktop: makes the window with this number the active one. Returns
    /// whether there is such a window.
    pub fn raise(&self, number: u64) -> Result<bool, Error> {
        Ok(self.service.raise(number)?)
    }

    /// Whether this system shows all text in the fixed font, and none in the font
    /// with outlines. That is so where the automatic tests read the screen, and
    /// where the window service does not say.
    pub fn fixed_font(&self) -> bool {
        self.service.fixed_font().unwrap_or(true)
    }

    /// Keeps a text for every program to paste, while this window is the active
    /// one. Of a longer text, the first 1000 bytes are kept. Returns whether the
    /// window service has taken it.
    pub fn copy(&self, text: &str) -> Result<bool, Error> {
        let mut data = [0; LARGEST_TEXT];
        let mut count = text.len().min(LARGEST_TEXT);
        while !text.is_char_boundary(count) {
            count -= 1;
        }
        data[..count].copy_from_slice(&text.as_bytes()[..count]);
        Ok(self.window.copy(count as u32, data)?)
    }

    /// Returns the text that was copied last, in whichever window. It is empty if
    /// there is none, or if this window is not the active one.
    pub fn paste(&self) -> Result<String, Error> {
        let reply = self.window.paste()?;
        let text = reply.data.get(..reply.count as usize).unwrap_or(&[]);
        Ok(String::from(core::str::from_utf8(text).unwrap_or("")))
    }

    /// Removes the window from the screen.
    pub fn close(self) -> Result<(), Error> {
        Ok(self.window.close()?)
    }
}
