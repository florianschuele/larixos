// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! The file service. It reads the file system on the disk and offers its files and
//! directories to other programs. So far, they can only be read.
//!
//! A program gets a handle for each file it opens. All of these handles lead to the
//! channel of this service. They differ in their labels, which tell the service which
//! open file a request is about.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use ext2::{Disk, Inode, SECTOR_SIZE, Volume};
use interfaces::disk;
use interfaces::files::{EntryReply, OpenReply, ReadReply, Service, serve};
use larix::protocol::Text;
use larix::{Channel, Error, Handle, Rights, println};

larix::main!(main);

/// How many files and directories can be open at the same time.
const MOST_OPEN: usize = 32;
const LARGEST_READ: usize = 1000;

/// The disk driver, as the code for the file system wants to see a disk.
struct Blocks(disk::Client);

impl Disk for Blocks {
    fn read(&mut self, sector: u64, data: &mut [u8; SECTOR_SIZE]) -> bool {
        match self.0.read(sector) {
            Ok(reply) if reply.done => {
                *data = reply.data;
                true
            }
            _ => false,
        }
    }

    fn write(&mut self, sector: u64, data: &[u8; SECTOR_SIZE]) -> bool {
        matches!(self.0.write(sector, *data), Ok(true))
    }
}

#[derive(Clone, Copy)]
struct Open {
    inode: Inode,
    /// Counts how often this place was used, so that the handle of a file that was
    /// closed does not lead to the next file at the same place.
    turn: u32,
}

struct Files {
    volume: Volume<Blocks>,
    /// A second handle for the channel of this service, to make labelled handles from.
    channel: Channel,
    open: [Option<Open>; MOST_OPEN],
    turns: u32,
    /// The place of the open file that the current request is about.
    current: Option<usize>,
}

impl Files {
    fn current(&self) -> Option<Open> {
        self.open[self.current?]
    }

    /// Reports a problem with the disk, and turns it into "nothing". A path that leads
    /// through a file is a mistake of the caller, not a problem.
    fn note<T>(&self, result: Result<T, ext2::Error>) -> Option<T> {
        match result {
            Ok(value) => Some(value),
            Err(ext2::Error::NotADirectory) => None,
            Err(error) => {
                println!("files: problem with the disk: {error:?}");
                None
            }
        }
    }

    /// Remembers an open file and returns a handle that stands for it.
    fn remember(&mut self, inode: Inode) -> Option<Handle> {
        let place = self.open.iter().position(Option::is_none)?;
        self.turns += 1;
        let label = (u64::from(self.turns) << 8 | place as u64) + 1;
        let handle = self
            .channel
            .labelled(Rights::CALL | Rights::GIVE, label)
            .ok()?;
        self.open[place] = Some(Open {
            inode,
            turn: self.turns,
        });
        Some(handle)
    }
}

/// The requests of other programs. The code that receives them and calls these
/// functions is generated from the description of the interface.
impl Service for Files {
    fn open(&mut self, path: Text<255>) -> OpenReply {
        let mut reply = OpenReply {
            found: false,
            directory: false,
            size: 0,
            file: None,
        };
        let found = self.volume.find(path.as_str());
        if let Some(Some(inode)) = self.note(found) {
            reply.file = self.remember(inode);
            reply.found = reply.file.is_some();
            reply.directory = inode.is_directory();
            reply.size = inode.size;
        }
        reply
    }

    fn read(&mut self, offset: u64, wanted: u32) -> ReadReply {
        let mut reply = ReadReply {
            count: 0,
            data: [0; LARGEST_READ],
        };
        if let Some(open) = self.current().filter(|open| open.inode.is_file()) {
            let wanted = LARGEST_READ.min(wanted as usize);
            let result = self
                .volume
                .read(&open.inode, offset, &mut reply.data[..wanted]);
            reply.count = self.note(result).unwrap_or(0) as u32;
        }
        reply
    }

    fn entry(&mut self, position: u64) -> EntryReply {
        let mut reply = EntryReply {
            found: false,
            next: 0,
            name: Text::new("").unwrap_or_else(|| unreachable!()),
        };
        let Some(open) = self.current().filter(|open| open.inode.is_directory()) else {
            return reply;
        };
        let result = self.volume.entry(&open.inode, position);
        if let Some(Some((entry, next))) = self.note(result)
            && let Some(name) = Text::from_bytes(entry.name())
        {
            reply = EntryReply {
                found: true,
                next,
                name,
            };
        }
        reply
    }

    fn close(&mut self) {
        if let Some(place) = self.current.take() {
            self.open[place] = None;
        }
    }

    /// The label of a handle names a place and the turn of the file that was there.
    /// The handle that the supervisor gives out has the label 0 and stands for no file.
    fn caller(&mut self, label: u64) {
        let place = (label.wrapping_sub(1) & 0xff) as usize;
        let turn = label.wrapping_sub(1) >> 8;
        let matches = |open: &Open| u64::from(open.turn) == turn;
        self.current = Some(place).filter(|&place| {
            label != 0
                && self
                    .open
                    .get(place)
                    .copied()
                    .flatten()
                    .is_some_and(|open| matches(&open))
        });
    }
}

fn main() {
    if let Err(error) = run() {
        println!("files: stopped, because {error}");
        larix::exit(1);
    }
}

fn run() -> Result<(), Error> {
    let channel = Channel::from(Handle::from_start(1));
    let disk = disk::Client::new(Channel::from(Handle::from_start(2)));
    let Ok(volume) = Volume::open(Blocks(disk)) else {
        println!("files: the disk has no file system that this service can read");
        return Err(Error::Unknown);
    };
    let rights = Rights::RECEIVE | Rights::CALL | Rights::GIVE;
    let mut files = Files {
        volume,
        channel: Channel::from(channel.handle().copy(rights)?),
        open: [None; MOST_OPEN],
        turns: 0,
        current: None,
    };
    println!("files: ready");
    serve(&channel, &mut files)
}
