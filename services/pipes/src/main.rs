// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! The pipe service. A pipe carries bytes from one program to another: what is written
//! into its one end is read from the other, in the same order.
//!
//! Each end is a handle that leads to the channel of this service. The label of the
//! handle tells the service which pipe and which end a request is about. The handle of
//! the service itself has no label, and only this handle allows to create pipes.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use interfaces::pipes::{CreateReply, ReadReply, Service, serve};
use larix::{Channel, Error, Handle, Rights, println};

larix::main!(main);

/// How many pipes can exist at the same time, and how many bytes a pipe holds until
/// they are read.
const MOST_PIPES: usize = 8;
const ROOM: usize = 2048;
const LARGEST_PIECE: usize = 1000;

/// The label of a handle for an end of a pipe is 1 more than: the place of the pipe in
/// the lowest 8 bits, then a bit that is set for the end for writing, then the turn.
///
/// The turn is the time at which the pipe was created, in microseconds since the start
/// of the system, or 1 more than the turn before if that is not later. No two pipes
/// get the same turn, also not after this service has started again and has forgotten
/// the old ones. A handle from an earlier life therefore never leads to a new pipe.
const PLACE_BITS: u64 = 0xff;
const WRITING_BIT: u64 = 0x100;
const TURN_SHIFT: u32 = 9;
const TURN_MASK: u64 = u64::MAX >> (TURN_SHIFT + 1);

struct Pipe {
    turn: u64,
    /// The bytes that are written and not read yet are in a ring: they start at
    /// `first` and go on at the start of the room when they reach its end.
    room: [u8; ROOM],
    first: usize,
    count: usize,
    reading_closed: bool,
    writing_closed: bool,
}

struct Pipes {
    /// A second handle for the channel of this service, to make labelled handles from.
    channel: Channel,
    pipes: [Option<Pipe>; MOST_PIPES],
    turns: u64,
    /// The place of the pipe that the current request is about, and whether it came
    /// through the end for writing.
    current: Option<(usize, bool)>,
    /// Whether the current request came through the handle of the service itself.
    by_service_handle: bool,
}

impl Pipes {
    /// The pipe of the current request, if the request came through this end.
    fn pipe(&mut self, writing: bool) -> Option<&mut Pipe> {
        let (place, _) = self.current.filter(|(_, end)| *end == writing)?;
        self.pipes[place].as_mut()
    }

    fn end(&self, place: usize, turn: u64, writing: bool) -> Option<Handle> {
        let bit = if writing { WRITING_BIT } else { 0 };
        let label = (turn << TURN_SHIFT | bit | place as u64) + 1;
        self.channel
            .labelled(Rights::CALL | Rights::GIVE, label)
            .ok()
    }
}

/// The requests of other programs. The code that receives them and calls these
/// functions is generated from the description of the interface. A function that
/// returns nothing is called again later, with the same values.
impl Service for Pipes {
    fn create(&mut self) -> CreateReply {
        let mut reply = CreateReply {
            done: false,
            reading: None,
            writing: None,
        };
        let free = self.pipes.iter().position(Option::is_none);
        let Some(place) = free.filter(|_| self.by_service_handle) else {
            return reply;
        };
        let now = larix::now().as_micros() as u64 & TURN_MASK;
        self.turns = now.max(self.turns + 1);
        reply.reading = self.end(place, self.turns, false);
        reply.writing = self.end(place, self.turns, true);
        if reply.reading.is_some() && reply.writing.is_some() {
            reply.done = true;
            self.pipes[place] = Some(Pipe {
                turn: self.turns,
                room: [0; ROOM],
                first: 0,
                count: 0,
                reading_closed: false,
                writing_closed: false,
            });
        }
        reply
    }

    fn read(&mut self, _position: u64, wanted: u32) -> Option<ReadReply> {
        let mut reply = ReadReply {
            done: false,
            count: 0,
            data: [0; LARGEST_PIECE],
        };
        let Some(pipe) = self.pipe(false).filter(|pipe| !pipe.reading_closed) else {
            return Some(reply);
        };
        // Nothing to read means waiting, unless nobody can write any more.
        if pipe.count == 0 && wanted != 0 && !pipe.writing_closed {
            return None;
        }
        let count = pipe.count.min(wanted as usize).min(LARGEST_PIECE);
        for (i, byte) in reply.data[..count].iter_mut().enumerate() {
            *byte = pipe.room[(pipe.first + i) % ROOM];
        }
        pipe.first = (pipe.first + count) % ROOM;
        pipe.count -= count;
        reply.done = true;
        reply.count = count as u32;
        Some(reply)
    }

    fn close(&mut self) {
        let Some((place, writing)) = self.current.take() else {
            return;
        };
        if let Some(pipe) = &mut self.pipes[place] {
            pipe.reading_closed |= !writing;
            pipe.writing_closed |= writing;
            if pipe.reading_closed && pipe.writing_closed {
                self.pipes[place] = None;
            }
        }
    }

    fn write(&mut self, _position: u64, count: u32, data: [u8; LARGEST_PIECE]) -> Option<bool> {
        let Some(pipe) = self.pipe(true) else {
            return Some(false);
        };
        let Some(data) = data.get(..count as usize) else {
            return Some(false);
        };
        if pipe.reading_closed || pipe.writing_closed {
            return Some(false);
        }
        // A piece goes into the pipe as a whole, so that the pieces of two writers do
        // not mix.
        if ROOM - pipe.count < data.len() {
            return None;
        }
        for (i, byte) in data.iter().enumerate() {
            pipe.room[(pipe.first + pipe.count + i) % ROOM] = *byte;
        }
        pipe.count += data.len();
        Some(true)
    }

    /// The label of a handle names a place, an end, and the turn of the pipe that was
    /// there. The handle that the supervisor gives out has the label 0 and stands for
    /// no pipe.
    fn caller(&mut self, label: u64) {
        self.by_service_handle = label == 0;
        let value = label.wrapping_sub(1);
        let place = (value & PLACE_BITS) as usize;
        let exists = label != 0
            && self
                .pipes
                .get(place)
                .and_then(Option::as_ref)
                .is_some_and(|pipe| pipe.turn == value >> TURN_SHIFT);
        self.current = exists.then_some((place, value & WRITING_BIT != 0));
    }
}

fn main() {
    if let Err(error) = run() {
        println!("pipes: stopped, because {error}");
        larix::exit(1);
    }
}

fn run() -> Result<(), Error> {
    let channel = Channel::from(Handle::from_start(1));
    let rights = Rights::RECEIVE | Rights::CALL | Rights::GIVE;
    let mut pipes = Pipes {
        channel: Channel::from(channel.handle().copy(rights)?),
        pipes: [const { None }; MOST_PIPES],
        turns: 0,
        current: None,
        by_service_handle: false,
    };
    println!("pipes: ready");
    serve(&channel, &mut pipes)
}
