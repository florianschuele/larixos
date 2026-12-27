// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! The window service (D16). Each window is memory that its program fills. This
//! service copies the windows onto the screen in their order, the active one on
//! top, with a title bar for each. It moves a pointer with the mouse, and hands
//! keys and clicks to the program whose window they are for.
//!
//! The service draws nothing for programs, and a program can reach only the windows
//! for which it holds a handle. The label of a handle tells the service which
//! window a request is about.
//!
//! Everything is first put together in a picture of its own and then copied to the
//! screen, so that no half-finished picture is ever visible.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use core::time::Duration;

use draw::{Area, Color, FONT_HEIGHT, FONT_WIDTH, Picture, Typeface, plain_layout};
use interfaces::windows::{
    CreateReply, NextEventReply, PasteReply, ResizeReply, ScreenSizeReply, Service, TakeEventReply,
    WindowAfterReply, serve,
};
use interfaces::{display, keyboard, mouse};
use larix::protocol::Text;
use larix::{Channel, Error, Handle, Memory, Rights, ScreenLayout, println};

larix::main!(main);

const MOST_WINDOWS: usize = 16;
const MOST_EVENTS: usize = 32;
/// The largest inside of a window, in pixels in each direction.
const LARGEST: u32 = 2048;

/// The title bar is as high as a line of text. A window is placed so that its title
/// starts at a multiple of the size of a character.
const TITLE_HEIGHT: u32 = FONT_HEIGHT;
const BORDER: u32 = 1;
/// How far a title in the font with outlines is from the left edge.
const TITLE_GAP: i32 = 4;
/// The argument with which the supervisor says that all text is in the fixed font.
const FIXED_FONT: &str = "fixed-font";
/// The square at the right end of the title bar that closes the window.
const CLOSE_WIDTH: u32 = 2 * FONT_WIDTH;
/// The square in the lower right corner of a window that gives it another size.
const GRIP: u32 = FONT_HEIGHT;
const GRIP_MARK: u32 = 6;
/// The smallest inside that the mouse can give a window.
const SMALLEST_WIDTH: u32 = CLOSE_WIDTH + 4 * FONT_WIDTH;
const SMALLEST_HEIGHT: u32 = FONT_HEIGHT;
/// How thick the frame is that shows the new size while the mouse chooses it.
const FRAME: u32 = 2;
/// Where the first window goes, and how far each further one is moved.
const FIRST_PLACE: i32 = 48;
const NEXT_PLACE: i32 = 32;
const PLACES: usize = 8;

const BACKGROUND: Color = Color::new(40, 70, 90);
const ACTIVE_TITLE: Color = Color::new(30, 60, 120);
const OTHER_TITLE: Color = Color::new(70, 70, 70);
const BORDER_COLOR: Color = Color::new(10, 10, 10);
const POINTER_COLOR: Color = Color::new(255, 160, 0);
const POINTER_SIZE: u32 = 8;

/// The bits of the notifications: a driver has keys or movements of the mouse, and
/// the driver for the screen has started and the screen is empty.
const NEW_INPUT: u64 = 1;
const SCREEN_IS_NEW: u64 = 2;

// The kinds of events, as the description of the interface lists them.
const KEY: u8 = 1;
const MOUSE: u8 = 2;
const CLOSE: u8 = 3;
const ACTIVE: u8 = 4;
const SIZE: u8 = 5;
const WINDOWS: u8 = 6;

/// The label of the handle that the supervisor gives to the desktop only.
const DESKTOP: u64 = u64::MAX;

const LEFT_BUTTON: u8 = 1;
/// The longest text that can be copied from one window to another.
const LARGEST_TEXT: usize = 1000;

/// How often the service looks whether the programs of its windows still run.
const TIME_BETWEEN_LOOKS: Duration = Duration::from_secs(1);

/// The label of a handle for a window is 1 more than: the place of the window in the
/// lowest 8 bits, and then its turn. No two windows get the same turn, also not
/// after this service has started again, see the pipe service.
const PLACE_BITS: u64 = 0xff;
const TURN_SHIFT: u32 = 8;
const TURN_MASK: u64 = u64::MAX >> (TURN_SHIFT + 1);

#[derive(Clone, Copy)]
struct Event {
    kind: u8,
    a: i32,
    b: i32,
    c: u32,
    /// It tells only where the mouse is now, with the buttons as they were. A
    /// later one of this kind can take its place. The place at which a button
    /// went down or came up is never replaced.
    only_moved: bool,
}

struct Window {
    turn: u64,
    /// Where the title bar starts on the screen. The inside lies below it.
    left: i32,
    top: i32,
    title: Text<64>,
    /// The inside, which the program fills.
    content: Picture,
    /// The inside in the size that the program has asked for. It takes the place of
    /// the content when the program has drawn it.
    next: Option<Picture>,
    events: [Event; MOST_EVENTS],
    event_count: usize,
    /// Who wants a notification when something happens to the window, and with
    /// which bits.
    watcher: Option<(Channel, u64)>,
    /// The notification did not arrive, because the program of the window has
    /// ended. The window is removed soon.
    gone: bool,
    /// It is a bar of the desktop: it has no title bar and no border, lies on top
    /// of all windows, and is not in their order.
    bar: bool,
}

impl Event {
    /// Something that happens to a window and has one value at most.
    const fn new(kind: u8, a: i32) -> Event {
        Event {
            kind,
            a,
            b: 0,
            c: 0,
            only_moved: false,
        }
    }
}

impl Window {
    /// The window with its border.
    fn area(&self) -> Area {
        self.area_with(self.content.width(), self.content.height())
    }

    /// How high its title bar is, and how thick its border: a bar has neither.
    fn title_height(&self) -> u32 {
        if self.bar { 0 } else { TITLE_HEIGHT }
    }

    fn border(&self) -> u32 {
        if self.bar { 0 } else { BORDER }
    }

    fn title_bar(&self) -> Area {
        Area::new(
            self.left,
            self.top,
            self.content.width(),
            self.title_height(),
        )
    }

    fn close_box(&self) -> Area {
        let width = CLOSE_WIDTH.min(self.content.width());
        let left = self.left + (self.content.width() - width) as i32;
        Area::new(left, self.top, width, self.title_height())
    }

    fn inside(&self) -> Area {
        Area::new(
            self.left,
            self.top + self.title_height() as i32,
            self.content.width(),
            self.content.height(),
        )
    }

    /// The square in the lower right corner of the inside. A bar has none.
    fn grip(&self) -> Area {
        let inside = self.inside();
        let size = if self.bar { 0 } else { GRIP };
        let width = size.min(inside.width);
        let height = size.min(inside.height);
        Area::new(
            inside.left + (inside.width - width) as i32,
            inside.top + (inside.height - height) as i32,
            width,
            height,
        )
    }

    /// What the window with its border would cover if its inside had this size.
    fn area_with(&self, width: u32, height: u32) -> Area {
        let border = self.border();
        Area::new(
            self.left - border as i32,
            self.top - border as i32,
            width + 2 * border,
            height + self.title_height() + 2 * border,
        )
    }

    /// Adds something for the program of the window. A place of the mouse takes the
    /// place of the one before it, if the program has not seen that yet. If there
    /// is no room, the oldest entry goes.
    fn tell(&mut self, event: Event) {
        if let Some((watcher, bits)) = &self.watcher {
            self.gone |= watcher.notify(*bits).is_err();
        }
        let last = self.events[..self.event_count].last_mut();
        if let Some(last) = last.filter(|last| last.only_moved && event.only_moved) {
            *last = event;
            return;
        }
        if self.event_count == MOST_EVENTS {
            self.events.copy_within(1.., 0);
            self.event_count -= 1;
        }
        self.events[self.event_count] = event;
        self.event_count += 1;
    }
}

struct Windows {
    /// A second handle for the channel of this service, to make labelled handles from.
    channel: Channel,
    display: display::Client,
    keyboard: keyboard::Client,
    mouse: mouse::Client,
    /// The screen, if its driver is there.
    screen: Option<Picture>,
    /// Everything is put together here before it goes to the screen.
    composed: Picture,
    windows: [Option<Window>; MOST_WINDOWS],
    /// The places of the windows from the lowest to the top one, which is the
    /// active one.
    order: [usize; MOST_WINDOWS],
    count: usize,
    turns: u64,
    created: usize,
    /// Where the pointer is, and which buttons of the mouse are held down.
    pointer: (i32, i32),
    buttons: u8,
    /// The window that the mouse moves at the moment, and where in its title bar
    /// the pointer holds it.
    moving: Option<(usize, i32, i32)>,
    /// The window to which the mouse gives another size at the moment, how far
    /// the pointer is from its lower right corner, and the size so far.
    sizing: Option<(usize, i32, i32, u32, u32)>,
    /// The font with outlines for the titles of the windows. Without it, they are
    /// in the fixed font, as all text is then.
    face: Option<Typeface>,
    /// The text that was copied last.
    copied: [u8; LARGEST_TEXT],
    copied_count: usize,
    /// When the service has looked the last time whether the programs of its
    /// windows still run.
    looked: Duration,
    /// The place of the window that the current request is about.
    current: Option<usize>,
    /// Whether the current request came through the handle of the service itself.
    by_service_handle: bool,
    /// Whether it came through the handle that only the desktop has.
    by_desktop: bool,
}

impl Windows {
    /// Asks the driver for the screen. Everything is drawn again afterwards.
    fn connect(&mut self) {
        let Ok(layout) = self.display.layout() else {
            return;
        };
        let Ok(Some(memory)) = self.display.screen() else {
            return;
        };
        let layout = ScreenLayout {
            width: layout.width,
            height: layout.height,
            stride: layout.stride,
            red_shift: layout.red_shift,
            green_shift: layout.green_shift,
            blue_shift: layout.blue_shift,
        };
        if self.composed.width() != layout.width || self.composed.height() != layout.height {
            self.composed = Picture::own(layout.width, layout.height);
            self.pointer = (layout.width as i32 / 2, layout.height as i32 / 2);
        }
        self.screen = Picture::new(&Memory::from(memory), layout).ok();
        // The whole screen is the largest picture there is. The checks report how
        // long it takes.
        let start = larix::now();
        self.show(self.composed.area());
        let time = larix::now().saturating_sub(start).as_nanos();
        let count = self.count;
        println!("windows: {time} ns for one picture with {count} windows");
    }

    fn pointer_area(&self) -> Area {
        Area::new(self.pointer.0, self.pointer.1, POINTER_SIZE, POINTER_SIZE)
    }

    /// Puts a part of the screen together again and shows it.
    fn show(&mut self, area: Area) {
        let area = self.composed.area().common(&area);
        if area.is_empty() {
            return;
        }
        self.composed.limit_to(area);
        self.composed.fill(area, BACKGROUND);
        for (level, &place) in self.order[..self.count].iter().enumerate() {
            let Some(window) = &self.windows[place] else {
                continue;
            };
            if window.area().common(&area).is_empty() {
                continue;
            }
            let active = level + 1 == self.count;
            let title_color = if active { ACTIVE_TITLE } else { OTHER_TITLE };
            self.composed.fill(window.area(), BORDER_COLOR);
            self.composed.fill(window.title_bar(), title_color);
            // The title does not reach into the square that closes the window.
            let letters =
                ((window.content.width().saturating_sub(CLOSE_WIDTH)) / FONT_WIDTH) as usize;
            let title = window.title.as_str();
            match &mut self.face {
                // In the font with outlines, a little away from the edge. A title
                // that is too long is cut off where the square starts.
                Some(face) => {
                    let room = window.content.width().saturating_sub(CLOSE_WIDTH);
                    let for_title = Area::new(window.left, window.top, room, TITLE_HEIGHT);
                    self.composed.limit_to(area.common(&for_title));
                    let left = window.left + TITLE_GAP;
                    self.composed.smooth_text(
                        face,
                        left,
                        window.top,
                        title,
                        Color::WHITE,
                        title_color,
                    );
                    self.composed.limit_to(area);
                }
                None => {
                    let shown = title.get(..letters.min(title.len())).unwrap_or("");
                    self.composed
                        .text(window.left, window.top, shown, Color::WHITE, title_color);
                }
            }
            let close = window.close_box();
            self.composed.text(
                close.left + (close.width / 2 - FONT_WIDTH / 2) as i32,
                close.top,
                "x",
                Color::WHITE,
                title_color,
            );
            let inside = window.inside();
            self.composed.draw(
                inside.left,
                inside.top,
                &window.content,
                window.content.area(),
            );
            // The mark in the corner that gives the window another size.
            let mark = GRIP_MARK.min(inside.width).min(inside.height);
            let corner = Area::new(
                inside.left + (inside.width - mark) as i32,
                inside.top + (inside.height - mark) as i32,
                mark,
                mark,
            );
            self.composed.fill(corner, BORDER_COLOR);
        }
        // The bars lie on top of all windows.
        for window in self.windows.iter().flatten().filter(|window| window.bar) {
            let inside = window.inside();
            self.composed.draw(
                inside.left,
                inside.top,
                &window.content,
                window.content.area(),
            );
        }
        // The frame of the size that the mouse is choosing.
        if let Some((place, _, _, width, height)) = self.sizing
            && let Some(window) = &self.windows[place]
        {
            let frame = window.area_with(width, height);
            let (right, bottom) = (
                frame.left + (frame.width - FRAME) as i32,
                frame.top + (frame.height - FRAME) as i32,
            );
            for side in [
                Area::new(frame.left, frame.top, frame.width, FRAME),
                Area::new(frame.left, bottom, frame.width, FRAME),
                Area::new(frame.left, frame.top, FRAME, frame.height),
                Area::new(right, frame.top, FRAME, frame.height),
            ] {
                self.composed.fill(side, Color::WHITE);
            }
        }
        self.composed.fill(self.pointer_area(), POINTER_COLOR);
        self.composed.limit_to_all();
        if let Some(screen) = &mut self.screen {
            screen.draw(area.left, area.top, &self.composed, area);
        }
    }

    /// The topmost window that has a place of the screen in it.
    fn window_at(&self, x: i32, y: i32) -> Option<usize> {
        let hit = |place: &&usize| {
            self.windows[**place]
                .as_ref()
                .is_some_and(|window| window.area().contains(x, y))
        };
        self.order[..self.count].iter().rev().find(hit).copied()
    }

    /// Whether the current request is about the active window.
    fn current_is_active(&self) -> bool {
        self.current.is_some() && self.current == self.active()
    }

    /// The bar that has a place of the screen in it.
    fn bar_at(&self, x: i32, y: i32) -> Option<usize> {
        self.windows.iter().position(|window| {
            window
                .as_ref()
                .is_some_and(|window| window.bar && window.area().contains(x, y))
        })
    }

    /// Tells the bars that there are other windows than before, or that another
    /// one is the active one.
    fn windows_changed(&mut self) {
        for window in self
            .windows
            .iter_mut()
            .flatten()
            .filter(|window| window.bar)
        {
            window.tell(Event::new(WINDOWS, 0));
        }
    }

    /// The number that the desktop knows a window by: the label of its handle.
    fn number(place: usize, window: &Window) -> u64 {
        (window.turn << TURN_SHIFT | place as u64) + 1
    }

    /// The place of the window that a label or a number stands for.
    fn place_of(&self, number: u64) -> Option<usize> {
        let value = number.checked_sub(1)?;
        let place = (value & PLACE_BITS) as usize;
        self.windows
            .get(place)
            .and_then(Option::as_ref)
            .is_some_and(|window| window.turn == value >> TURN_SHIFT)
            .then_some(place)
    }

    fn active(&self) -> Option<usize> {
        self.count.checked_sub(1).map(|top| self.order[top])
    }

    /// Makes a window the top one, and tells the programs whose windows change.
    fn raise(&mut self, place: usize) {
        let before = self.active();
        if before == Some(place) {
            return;
        }
        let level = self.order[..self.count].iter().position(|&p| p == place);
        let Some(level) = level else {
            return;
        };
        self.order.copy_within(level + 1..self.count, level);
        self.order[self.count - 1] = place;
        for (changed, now) in [(before, 0), (Some(place), 1)] {
            if let Some(window) = changed.and_then(|place| self.windows[place].as_mut()) {
                window.tell(Event::new(ACTIVE, now));
                let area = window.area();
                self.show(area);
            }
        }
        self.windows_changed();
    }

    fn remove(&mut self, place: usize) {
        let Some(window) = self.windows[place].take() else {
            return;
        };
        if let Some(level) = self.order[..self.count].iter().position(|&p| p == place) {
            self.order.copy_within(level + 1..self.count, level);
            self.count -= 1;
        }
        if self.moving.is_some_and(|(moved, _, _)| moved == place) {
            self.moving = None;
        }
        if let Some((sized, _, _, width, height)) = self.sizing
            && sized == place
        {
            self.sizing = None;
            self.show(window.area_with(width, height));
        }
        self.show(window.area());
        if window.bar {
            return;
        }
        // The window below is the active one now.
        if let Some(window) = self.active().and_then(|place| self.windows[place].as_mut()) {
            window.tell(Event::new(ACTIVE, 1));
            let area = window.area();
            self.show(area);
        }
        self.windows_changed();
    }

    /// Takes what the mouse has done since the last time.
    fn mouse_moved(&mut self, right: i32, down: i32, buttons: u8) {
        let before = self.pointer_area();
        let most = |size: u32| size as i32 - 1;
        self.pointer.0 = (self.pointer.0 + right).clamp(0, most(self.composed.width()));
        self.pointer.1 = (self.pointer.1 + down).clamp(0, most(self.composed.height()));
        let (x, y) = self.pointer;
        let pressed = buttons & !self.buttons & LEFT_BUTTON != 0;
        let released = self.buttons & !buttons & LEFT_BUTTON != 0;
        let only_moved = buttons == self.buttons;
        // A bar gets everything that the mouse does on it, and nothing else
        // changes: no window becomes the active one.
        if self.moving.is_none()
            && self.sizing.is_none()
            && let Some(window) = self
                .bar_at(x, y)
                .and_then(|place| self.windows[place].as_mut())
        {
            self.buttons = buttons;
            window.tell(Event {
                kind: MOUSE,
                a: x - window.left,
                b: y - window.top,
                c: buttons.into(),
                only_moved,
            });
            self.show(before.around(&self.pointer_area()));
            return;
        }
        self.buttons = buttons;

        if pressed && let Some(place) = self.window_at(x, y) {
            self.raise(place);
            if let Some(window) = &mut self.windows[place] {
                if window.close_box().contains(x, y) {
                    window.tell(Event::new(CLOSE, 0));
                } else if window.title_bar().contains(x, y) {
                    self.moving = Some((place, x - window.left, y - window.top));
                } else if window.grip().contains(x, y) {
                    let inside = window.inside();
                    let right = inside.left + inside.width as i32;
                    let bottom = inside.top + inside.height as i32;
                    self.sizing = Some((place, right - x, bottom - y, inside.width, inside.height));
                }
            }
        }
        if released {
            self.moving = None;
            // The program learns which size the person wants. The window changes
            // when the program has drawn it in that size.
            if let Some((place, _, _, width, height)) = self.sizing.take()
                && let Some(window) = &mut self.windows[place]
            {
                if (width, height) != (window.content.width(), window.content.height()) {
                    window.tell(Event {
                        kind: SIZE,
                        a: width as i32,
                        b: height as i32,
                        c: 0,
                        only_moved: false,
                    });
                }
                let frame = window.area_with(width, height);
                self.show(frame);
            }
        }
        if let Some((place, from_right, from_bottom, old_width, old_height)) = self.sizing
            && let Some(window) = &self.windows[place]
        {
            // The size changes in steps of the size of a character, like the place.
            let inside = window.inside();
            let size = |wanted: i32, step: u32, smallest: u32| {
                let wanted = wanted.clamp(smallest as i32, LARGEST as i32) as u32;
                wanted - wanted % step
            };
            let width = size(x + from_right - inside.left, FONT_WIDTH, SMALLEST_WIDTH);
            let height = size(y + from_bottom - inside.top, FONT_HEIGHT, SMALLEST_HEIGHT);
            if (width, height) != (old_width, old_height) {
                let old = window.area_with(old_width, old_height);
                let new = window.area_with(width, height);
                self.sizing = Some((place, from_right, from_bottom, width, height));
                self.show(old.around(&new));
            }
            self.show(before.around(&self.pointer_area()));
            return;
        }
        if let Some((place, held_x, held_y)) = self.moving
            && let Some(window) = &mut self.windows[place]
        {
            // A window moves in steps of the size of a character, so that its
            // title stays where the tests can read it.
            let step = |value: i32, size: u32| value - value.rem_euclid(size as i32);
            let old = window.area();
            window.left = step(x - held_x, FONT_WIDTH);
            window.top = step(y - held_y, FONT_HEIGHT);
            let new = window.area();
            if old != new {
                self.show(old.around(&new));
            }
        } else if let Some(window) = self.active().and_then(|place| self.windows[place].as_mut()) {
            // The active window learns where the mouse is while it is inside of it,
            // and about every button.
            let inside = window.inside();
            if inside.contains(x, y) {
                window.tell(Event {
                    kind: MOUSE,
                    a: x - inside.left,
                    b: y - inside.top,
                    c: buttons.into(),
                    only_moved,
                });
            }
        }
        self.show(before.around(&self.pointer_area()));
    }

    /// Removes the windows of programs that have ended. A program that is ended
    /// from outside cannot close its windows. With `ask`, every program that has
    /// asked for notifications gets an empty one, which fails if it has ended.
    fn remove_left_behind(&mut self, ask: bool) {
        if ask {
            self.looked = larix::now();
        }
        for place in 0..MOST_WINDOWS {
            let Some(window) = &mut self.windows[place] else {
                continue;
            };
            if ask && let Some((watcher, _)) = &window.watcher {
                window.gone |= watcher.notify(0).is_err();
            }
            if window.gone {
                self.remove(place);
            }
        }
    }

    /// Fetches what the drivers have: keys for the active window, and what the mouse
    /// has done.
    fn take_input(&mut self) {
        while let Ok(key) = self.keyboard.take_key() {
            if !key.found {
                break;
            }
            if let Some(window) = self.active().and_then(|place| self.windows[place].as_mut()) {
                window.tell(Event {
                    kind: KEY,
                    a: key.key.into(),
                    b: key.down.into(),
                    c: 0,
                    only_moved: false,
                });
            }
        }
        while let Ok(moved) = self.mouse.take() {
            if !moved.found {
                break;
            }
            self.mouse_moved(moved.right, moved.down, moved.buttons);
        }
    }
}

/// The requests of other programs. The code that receives them and calls these
/// functions is generated from the description of the interface. A function that
/// returns nothing is called again later, with the same values.
impl Service for Windows {
    fn create(&mut self, width: u32, height: u32, title: Text<64>) -> CreateReply {
        let mut reply = CreateReply {
            done: false,
            window: None,
            pixels: None,
        };
        let free = self.windows.iter().position(Option::is_none);
        let sizes = 1..=LARGEST;
        let (Some(place), true, true) = (
            free,
            self.by_service_handle || self.by_desktop,
            sizes.contains(&width) && sizes.contains(&height),
        ) else {
            return reply;
        };
        let bar = self.by_desktop;
        let layout = plain_layout(width, height);
        let Ok(memory) = Memory::create(layout.size()) else {
            return reply;
        };
        let Ok(content) = Picture::new(&memory, layout) else {
            return reply;
        };
        let now = larix::now().as_micros() as u64 & TURN_MASK;
        self.turns = now.max(self.turns + 1);
        let label = (self.turns << TURN_SHIFT | place as u64) + 1;
        reply.window = self
            .channel
            .labelled(Rights::CALL | Rights::GIVE, label)
            .ok();
        // Only a handle that may be given away can go into a message.
        let rights = Rights::READ | Rights::WRITE | Rights::GIVE;
        reply.pixels = memory.handle().copy(rights).ok();
        if reply.window.is_none() || reply.pixels.is_none() {
            return reply;
        }
        // A bar lies at the lower edge of the screen. Every other window gets the
        // next of a few places.
        let (left, top) = if bar {
            (0, self.composed.height() as i32 - height as i32)
        } else {
            let offset = (self.created % PLACES) as i32 * NEXT_PLACE;
            self.created += 1;
            (FIRST_PLACE + offset, FIRST_PLACE + offset)
        };
        self.windows[place] = Some(Window {
            turn: self.turns,
            left,
            top,
            title,
            content,
            next: None,
            events: [Event::new(0, 0); MOST_EVENTS],
            event_count: 0,
            watcher: None,
            gone: false,
            bar,
        });
        if bar {
            let area = Area::new(left, top, width, height);
            self.show(area);
            reply.done = true;
            return reply;
        }
        self.order[self.count] = place;
        self.count += 1;
        // The new window is the active one. The one below it is told so.
        let below = self.count.checked_sub(2).map(|level| self.order[level]);
        for (changed, now) in [(below, 0), (Some(place), 1)] {
            if let Some(window) = changed.and_then(|place| self.windows[place].as_mut()) {
                window.tell(Event::new(ACTIVE, now));
                let area = window.area();
                self.show(area);
            }
        }
        self.windows_changed();
        reply.done = true;
        reply
    }

    fn changed(&mut self, left: u32, top: u32, width: u32, height: u32) -> bool {
        let Some(window) = self.current.and_then(|place| self.windows[place].as_mut()) else {
            return false;
        };
        // The program has drawn the window in its new size. Everything that the
        // old or the new one covers is shown again.
        if let Some(next) = window.next.take() {
            let old = window.area();
            window.content = next;
            let both = old.around(&window.area());
            self.show(both);
            return true;
        }
        let inside = window.inside();
        let part = Area::new(
            inside.left.saturating_add_unsigned(left),
            inside.top.saturating_add_unsigned(top),
            width,
            height,
        );
        self.show(inside.common(&part));
        true
    }

    fn next_event(&mut self) -> Option<NextEventReply> {
        let Some(window) = self.current.and_then(|place| self.windows[place].as_mut()) else {
            return Some(NextEventReply {
                done: false,
                kind: 0,
                a: 0,
                b: 0,
                c: 0,
            });
        };
        if window.event_count == 0 {
            return None;
        }
        let event = window.events[0];
        window.events.copy_within(1..window.event_count, 0);
        window.event_count -= 1;
        Some(NextEventReply {
            done: true,
            kind: event.kind,
            a: event.a,
            b: event.b,
            c: event.c,
        })
    }

    fn watch(&mut self, watcher: Option<Handle>, bits: u64) -> bool {
        let Some(window) = self.current.and_then(|place| self.windows[place].as_mut()) else {
            return false;
        };
        window.watcher = watcher.map(|handle| (Channel::from(handle), bits));
        // What has happened before the program asked is waiting for it.
        if window.event_count != 0
            && let Some((watcher, bits)) = &window.watcher
        {
            window.gone |= watcher.notify(*bits).is_err();
        }
        window.watcher.is_some()
    }

    fn take_event(&mut self) -> TakeEventReply {
        let exists = self
            .current
            .is_some_and(|place| self.windows[place].is_some());
        let event = self.next_event().filter(|_| exists);
        TakeEventReply {
            done: exists,
            kind: event.as_ref().map_or(0, |event| event.kind),
            a: event.as_ref().map_or(0, |event| event.a),
            b: event.as_ref().map_or(0, |event| event.b),
            c: event.as_ref().map_or(0, |event| event.c),
        }
    }

    fn copy(&mut self, count: u32, data: [u8; LARGEST_TEXT]) -> bool {
        let text = data.get(..count as usize);
        let (Some(text), true) = (text, self.current_is_active()) else {
            return false;
        };
        self.copied[..text.len()].copy_from_slice(text);
        self.copied_count = text.len();
        true
    }

    fn paste(&mut self) -> PasteReply {
        let done = self.current_is_active();
        PasteReply {
            done,
            count: if done { self.copied_count as u32 } else { 0 },
            data: if done { self.copied } else { [0; LARGEST_TEXT] },
        }
    }

    fn close(&mut self) {
        if let Some(place) = self.current.take() {
            self.remove(place);
        }
    }

    fn resize(&mut self, width: u32, height: u32) -> ResizeReply {
        let mut reply = ResizeReply {
            done: false,
            pixels: None,
        };
        let sizes = 1..=LARGEST;
        let Some(window) = self.current.and_then(|place| self.windows[place].as_mut()) else {
            return reply;
        };
        if !sizes.contains(&width) || !sizes.contains(&height) || window.bar {
            return reply;
        }
        let layout = plain_layout(width, height);
        let Ok(memory) = Memory::create(layout.size()) else {
            return reply;
        };
        let Ok(mut next) = Picture::new(&memory, layout) else {
            return reply;
        };
        // A program that draws only what has changed finds the rest in its place.
        next.draw(0, 0, &window.content, window.content.area());
        let rights = Rights::READ | Rights::WRITE | Rights::GIVE;
        reply.pixels = memory.handle().copy(rights).ok();
        if reply.pixels.is_some() {
            window.next = Some(next);
            reply.done = true;
        }
        reply
    }

    fn fixed_font(&mut self) -> bool {
        self.face.is_none()
    }

    fn screen_size(&mut self) -> ScreenSizeReply {
        ScreenSizeReply {
            width: self.composed.width(),
            height: self.composed.height(),
        }
    }

    fn window_after(&mut self, number: u64) -> WindowAfterReply {
        let mut reply = WindowAfterReply {
            done: self.by_desktop,
            found: false,
            number: 0,
            title: Text::default(),
            active: false,
        };
        if !self.by_desktop {
            return reply;
        }
        let windows = self.windows.iter().enumerate();
        let next = windows
            .filter_map(|(place, window)| Some((place, window.as_ref()?)))
            .filter(|(_, window)| !window.bar)
            .map(|(place, window)| (Self::number(place, window), place, window))
            .filter(|(found, _, _)| *found > number)
            .min_by_key(|(found, _, _)| *found);
        if let Some((found, place, window)) = next {
            reply.found = true;
            reply.number = found;
            reply.title = window.title;
            reply.active = self.active() == Some(place);
        }
        reply
    }

    fn raise(&mut self, number: u64) -> bool {
        let place = self.place_of(number).filter(|_| self.by_desktop);
        let Some(place) = place else {
            return false;
        };
        Windows::raise(self, place);
        true
    }

    fn caller(&mut self, label: u64) {
        self.by_service_handle = label == 0;
        self.by_desktop = label == DESKTOP;
        self.current = self.place_of(label).filter(|_| !self.by_desktop);
    }

    fn notified(&mut self, bits: u64) {
        if bits & SCREEN_IS_NEW != 0 {
            self.connect();
        }
        if bits & NEW_INPUT != 0 {
            self.take_input();
        }
    }

    fn asked_again(&mut self) {
        // Programs that ask for something all the time leave no time in which
        // nothing arrives. So the service also looks here, when it is time.
        let ask = larix::now().saturating_sub(self.looked) >= TIME_BETWEEN_LOOKS;
        self.remove_left_behind(ask);
    }

    fn longest_wait(&self) -> Option<Duration> {
        Some(TIME_BETWEEN_LOOKS)
    }

    fn nothing_arrived(&mut self) {
        self.remove_left_behind(true);
    }
}

fn main() {
    if let Err(error) = run() {
        println!("windows: stopped, because {error}");
        larix::exit(1);
    }
}

fn run() -> Result<(), Error> {
    let channel = Channel::from(Handle::from_start(1));
    let rights = Rights::RECEIVE | Rights::CALL | Rights::GIVE;
    let mut windows = Windows {
        channel: Channel::from(channel.handle().copy(rights)?),
        display: display::Client::new(Channel::from(Handle::from_start(2))),
        keyboard: keyboard::Client::new(Channel::from(Handle::from_start(3))),
        mouse: mouse::Client::new(Channel::from(Handle::from_start(4))),
        screen: None,
        composed: Picture::own(1, 1),
        windows: [const { None }; MOST_WINDOWS],
        order: [0; MOST_WINDOWS],
        count: 0,
        turns: 0,
        created: 0,
        pointer: (0, 0),
        buttons: 0,
        moving: None,
        sizing: None,
        face: match larix::arguments().any(|argument| argument == FIXED_FONT) {
            true => None,
            false => Typeface::new(TITLE_HEIGHT),
        },
        copied: [0; LARGEST_TEXT],
        copied_count: 0,
        looked: Duration::ZERO,
        current: None,
        by_service_handle: false,
        by_desktop: false,
    };
    windows.connect();
    println!("windows: ready");
    // What was typed or moved before this start is waiting in the driver.
    windows.take_input();
    serve(&channel, &mut windows)
}
