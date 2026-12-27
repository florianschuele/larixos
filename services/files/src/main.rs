// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! The file service. It reads and changes the file system on the disk and offers its
//! files and directories to other programs.
//!
//! A program gets a handle for each file it opens. All of these handles lead to the
//! channel of this service. They differ in their labels, which tell the service which
//! open file a request is about, and whether the handle allows to write to it.
//!
//! The handle of the service itself has no label. Only this handle allows requests
//! with a path, so a program that is given an open file cannot reach other files.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use ext2::{Disk, Inode, SECTOR_SIZE, Volume};
use interfaces::disk;
use interfaces::files::{CreateReply, EntryReply, OpenReply, ReadReply, Service, serve};
use larix::protocol::Text;
use larix::{Channel, Error, Handle, Rights, println};

larix::main!(main);

/// How many files and directories can be open at the same time.
const MOST_OPEN: usize = 32;
const LARGEST_READ: usize = 1000;
const LARGEST_WRITE: usize = 1000;

/// The label of a handle for an open file is 1 more than: the place of the file in
/// the lowest 8 bits, then a bit for the right to write, then the turn.
///
/// The turn is the time of the opening in microseconds since the start of the system,
/// or 1 more than the turn before if that is not later. No two files get the same
/// turn, also not after this service has started again and has forgotten the old
/// ones. A handle from an earlier life therefore never leads to a new file.
const PLACE_BITS: u64 = 0xff;
const WRITE_BIT: u64 = 0x100;
const TURN_SHIFT: u32 = 9;
const TURN_MASK: u64 = u64::MAX >> (TURN_SHIFT + 1);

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
    /// Whether the handle allows to write.
    write: bool,
    /// Counts how often this place was used, so that the handle of a file that was
    /// closed does not lead to the next file at the same place.
    turn: u64,
}

struct Files {
    volume: Volume<Blocks>,
    /// A second handle for the channel of this service, to make labelled handles from.
    channel: Channel,
    open: [Option<Open>; MOST_OPEN],
    turns: u64,
    /// The place of the open file that the current request is about.
    current: Option<usize>,
    /// Whether the current request came through the handle of the service itself.
    by_service_handle: bool,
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
    fn remember(&mut self, inode: Inode, write: bool) -> Option<Handle> {
        let place = self.open.iter().position(Option::is_none)?;
        let now = larix::now().as_micros() as u64 & TURN_MASK;
        self.turns = now.max(self.turns + 1);
        let write_bit = if write { WRITE_BIT } else { 0 };
        let label = (self.turns << TURN_SHIFT | write_bit | place as u64) + 1;
        let handle = self
            .channel
            .labelled(Rights::CALL | Rights::GIVE, label)
            .ok()?;
        self.open[place] = Some(Open {
            inode,
            write,
            turn: self.turns,
        });
        Some(handle)
    }

    /// Several handles can stand for the same file or directory. After a change, all
    /// of them have to know its new size and its new blocks.
    fn changed(&mut self, inode: &Inode) {
        for open in self.open.iter_mut().flatten() {
            if open.inode.number() == inode.number() {
                open.inode = *inode;
            }
        }
    }

    fn is_open(&self, inode: &Inode) -> bool {
        let same = |open: &Open| open.inode.number() == inode.number();
        self.open.iter().flatten().any(same)
    }

    /// Splits a path into the directory that it leads through and the last name, and
    /// looks for that directory. Only the handle of the service allows this.
    fn directory_of<'a>(&mut self, path: &'a str) -> Option<(Inode, &'a [u8])> {
        if !self.by_service_handle {
            return None;
        }
        let path = path.trim_end_matches('/');
        let (directory, name) = path.rsplit_once('/').unwrap_or(("", path));
        let found = self.volume.find(directory);
        let inode = self.note(found)??;
        Some((inode, name.as_bytes()))
    }

    /// Reports a problem with the disk after a change. What a caller can cause by
    /// itself, such as a name that exists, is not a problem.
    fn done(&self, result: Result<(), ext2::Error>) -> bool {
        use ext2::Error::{
            BadName, Exists, Full, Missing, NotADirectory, NotAFile, NotEmpty, Unsupported,
        };
        match result {
            Ok(()) => true,
            Err(
                BadName | Exists | Full | Missing | NotADirectory | NotAFile | NotEmpty
                | Unsupported(_),
            ) => false,
            Err(error) => {
                println!("files: problem with the disk: {error:?}");
                false
            }
        }
    }
}

/// The requests of other programs. The code that receives them and calls these
/// functions is generated from the description of the interface.
impl Service for Files {
    fn open(&mut self, path: Text<255>, write: bool) -> OpenReply {
        let mut reply = OpenReply {
            found: false,
            directory: false,
            size: 0,
            file: None,
        };
        if !self.by_service_handle {
            return reply;
        }
        let found = self.volume.find(path.as_str());
        if let Some(Some(inode)) = self.note(found)
            && !(write && !inode.is_file())
        {
            reply.file = self.remember(inode, write);
            reply.found = reply.file.is_some();
            reply.directory = inode.is_directory();
            reply.size = inode.size;
        }
        reply
    }

    fn read(&mut self, offset: u64, wanted: u32) -> ReadReply {
        let mut reply = ReadReply {
            done: false,
            count: 0,
            data: [0; LARGEST_READ],
        };
        if let Some(open) = self.current().filter(|open| open.inode.is_file()) {
            let wanted = LARGEST_READ.min(wanted as usize);
            let result = self
                .volume
                .read(&open.inode, offset, &mut reply.data[..wanted]);
            if let Some(count) = self.note(result) {
                reply.done = true;
                reply.count = count as u32;
            }
        }
        reply
    }

    fn entry(&mut self, position: u64) -> EntryReply {
        let mut reply = EntryReply {
            done: false,
            found: false,
            next: 0,
            name: Text::new("").unwrap_or_else(|| unreachable!()),
        };
        let Some(open) = self.current().filter(|open| open.inode.is_directory()) else {
            return reply;
        };
        let result = self.volume.entry(&open.inode, position);
        let Some(entry) = self.note(result) else {
            return reply;
        };
        reply.done = true;
        if let Some((entry, next)) = entry
            && let Some(name) = Text::from_bytes(entry.name())
        {
            reply = EntryReply {
                done: true,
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

    fn write(&mut self, offset: u64, count: u32, data: [u8; LARGEST_WRITE]) -> bool {
        let Some(mut open) = self.current().filter(|open| open.write) else {
            return false;
        };
        let Some(data) = data.get(..count as usize) else {
            return false;
        };
        let result = self.volume.write(&mut open.inode, offset, data);
        // Also after a failure, a part of the data can be in the file.
        self.changed(&open.inode);
        self.done(result)
    }

    fn create(&mut self, path: Text<255>) -> CreateReply {
        let mut reply = CreateReply {
            done: false,
            file: None,
        };
        // Without a free place, the file would exist, but the caller would not get it.
        if self.open.iter().all(Option::is_some) {
            return reply;
        }
        let Some((mut directory, name)) = self.directory_of(path.as_str()) else {
            return reply;
        };
        let result = self.volume.create(&mut directory, name);
        self.changed(&directory);
        match result {
            Ok(inode) => {
                reply.file = self.remember(inode, true);
                reply.done = reply.file.is_some();
            }
            Err(error) => {
                self.done(Err(error));
            }
        }
        reply
    }

    fn remove(&mut self, path: Text<255>) -> bool {
        let Some((directory, name)) = self.directory_of(path.as_str()) else {
            return false;
        };
        let found = self.volume.lookup(&directory, name);
        let Some(Some(number)) = self.note(found) else {
            return false;
        };
        let inode = self.volume.inode(number);
        if self.note(inode).is_none_or(|inode| self.is_open(&inode)) {
            return false;
        }
        let result = self.volume.remove(&directory, name);
        self.done(result)
    }

    fn create_directory(&mut self, path: Text<255>) -> bool {
        let Some((mut directory, name)) = self.directory_of(path.as_str()) else {
            return false;
        };
        let result = self.volume.create_directory(&mut directory, name);
        self.changed(&directory);
        self.done(result.map(|_| ()))
    }

    fn remove_directory(&mut self, path: Text<255>) -> bool {
        let Some((mut directory, name)) = self.directory_of(path.as_str()) else {
            return false;
        };
        let found = self.volume.lookup(&directory, name);
        let Some(Some(number)) = self.note(found) else {
            return false;
        };
        let inode = self.volume.inode(number);
        if self.note(inode).is_none_or(|inode| self.is_open(&inode)) {
            return false;
        }
        let result = self.volume.remove_directory(&mut directory, name);
        self.changed(&directory);
        self.done(result)
    }

    fn rename(&mut self, from: Text<255>, to: Text<255>) -> bool {
        let Some((source, name)) = self.directory_of(from.as_str()) else {
            return false;
        };
        let Some((target, new_name)) = self.directory_of(to.as_str()) else {
            return false;
        };
        let found = self.volume.lookup(&source, name);
        let Some(Some(number)) = self.note(found) else {
            return false;
        };
        let inode = self.volume.inode(number);
        if self.note(inode).is_none_or(|inode| self.is_open(&inode)) {
            return false;
        }
        let result = self
            .volume
            .rename(source.number(), name, target.number(), new_name);
        // Both directories can have changed, for those who have them open.
        for directory in [source.number(), target.number()] {
            let now = self.volume.inode(directory);
            if let Some(now) = self.note(now) {
                self.changed(&now);
            }
        }
        self.done(result)
    }

    /// The label of a handle names a place and the turn of the file that was there.
    /// The handle that the supervisor gives out has the label 0 and stands for no file.
    fn caller(&mut self, label: u64) {
        self.by_service_handle = label == 0;
        let value = label.wrapping_sub(1);
        let place = (value & PLACE_BITS) as usize;
        let matches = |open: &Open| {
            open.turn == value >> TURN_SHIFT && open.write == (value & WRITE_BIT != 0)
        };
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
        by_service_handle: false,
    };
    println!("files: ready");
    serve(&channel, &mut files)
}
