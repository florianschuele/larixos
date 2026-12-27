// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

use core::sync::atomic::{AtomicU64, Ordering};

use interfaces::files::Client;
use interfaces::{console, pipes, supervisor};
use larix::protocol::Text;
use larix::{Channel, Handle};

use crate::Error;
use crate::directory::{LONGEST_PATH, resolve};

/// The places of the handles that a program finds when it starts.
const INPUT: u64 = 1;
const OUTPUT: u64 = 2;
const ERRORS: u64 = 3;
pub(crate) const FILE_SERVICE: u64 = 4;
pub(crate) const PIPE_SERVICE: u64 = 5;
pub(crate) const SUPERVISOR: u64 = 6;
pub(crate) const WINDOW_SERVICE: u64 = 7;

/// The largest piece that fits into one request.
const LARGEST_PIECE: usize = 1000;

/// How far the program has read its input and written its output and its errors, in
/// case they are files. All values for the same one share the position.
static INPUT_POSITION: AtomicU64 = AtomicU64::new(0);
static OUTPUT_POSITION: AtomicU64 = AtomicU64::new(0);
static ERRORS_POSITION: AtomicU64 = AtomicU64::new(0);

/// Something to read from or to write to: a file on a disk, the console or an end of a
/// pipe. All of them understand the same requests.
///
/// Reading and writing go on where the last one has ended.
#[derive(Debug)]
pub struct File {
    /// Always there, until the value disappears.
    client: Option<Client>,
    /// The position of a file that this program has opened.
    position: u64,
    /// The position of one of the three files from the start of the program.
    shared: Option<&'static AtomicU64>,
}

impl File {
    fn opened(handle: Handle) -> File {
        File {
            client: Some(Client::new(Channel::from(handle))),
            position: 0,
            shared: None,
        }
    }

    /// Something that answers the requests of files behind this handle. A terminal
    /// makes the input and the output of its shell from a channel of its own
    /// like this.
    pub fn from_handle(handle: Handle) -> File {
        File::opened(handle)
    }

    fn standard(place: u64, position: &'static AtomicU64) -> File {
        File {
            client: Some(Client::new(Channel::from(Handle::from_start(place)))),
            position: 0,
            shared: Some(position),
        }
    }

    fn client(&self) -> Result<&Client, Error> {
        self.client.as_ref().ok_or(Error::Refused)
    }

    fn position(&self) -> u64 {
        self.shared
            .map_or(self.position, |shared| shared.load(Ordering::Relaxed))
    }

    fn advance(&mut self, count: usize) {
        match self.shared {
            Some(shared) => {
                shared.fetch_add(count as u64, Ordering::Relaxed);
            }
            None => self.position += count as u64,
        }
    }

    /// The channel that leads to the file, to give it to another program.
    pub(crate) fn channel(&self) -> Result<&Channel, Error> {
        Ok(self.client()?.channel())
    }

    /// Reads the next bytes into the buffer. Returns how many there were. That can be
    /// fewer than the buffer holds, and is 0 only at the end.
    pub fn read(&mut self, buffer: &mut [u8]) -> Result<usize, Error> {
        let wanted = buffer.len().min(LARGEST_PIECE);
        if wanted == 0 {
            return Ok(0);
        }
        let reply = self.client()?.read(self.position(), wanted as u32)?;
        let data = reply.data.get(..reply.count as usize);
        let Some(data) = data.filter(|data| reply.done && data.len() <= wanted) else {
            return Err(Error::Refused);
        };
        buffer[..data.len()].copy_from_slice(data);
        self.advance(data.len());
        Ok(data.len())
    }

    /// Writes all of these bytes.
    pub fn write(&mut self, bytes: &[u8]) -> Result<(), Error> {
        for piece in bytes.chunks(LARGEST_PIECE) {
            let mut data = [0; LARGEST_PIECE];
            data[..piece.len()].copy_from_slice(piece);
            let count = piece.len() as u32;
            if !self.client()?.write(self.position(), count, data)? {
                return Err(Error::Refused);
            }
            self.advance(piece.len());
        }
        Ok(())
    }

    /// Tells the service that this program does not use the file any more.
    pub fn close(self) -> Result<(), Error> {
        Ok(self.client()?.close()?)
    }
}

/// The three files from the start belong to the program as a whole. Their handles stay
/// when one of these values disappears.
impl Drop for File {
    fn drop(&mut self) {
        if self.shared.is_some() {
            core::mem::forget(self.client.take());
        }
    }
}

/// Where the program reads from, unless it is told something else.
pub fn input() -> File {
    File::standard(INPUT, &INPUT_POSITION)
}

/// Where the program writes its results to.
pub fn output() -> File {
    File::standard(OUTPUT, &OUTPUT_POSITION)
}

/// Where the program writes to when something goes wrong, so that this does not mix
/// with its results.
pub fn errors() -> File {
    File::standard(ERRORS, &ERRORS_POSITION)
}

/// The file service. Its handle stays when this value disappears.
pub(crate) fn with_service<T>(action: impl FnOnce(&Client) -> T) -> T {
    let service = Client::new(Channel::from(Handle::from_start(FILE_SERVICE)));
    let result = action(&service);
    core::mem::forget(service);
    result
}

/// What a path leads to, whether it is a directory, and its size in bytes.
fn open_any(path: &str, write: bool) -> Result<(File, bool, u64), Error> {
    let mut whole = [0; LONGEST_PATH];
    let path = Text::new(resolve(path, &mut whole)?).ok_or(Error::LongPath)?;
    let reply = with_service(|service| service.open(path, write))?;
    match reply.file {
        Some(handle) if reply.found => Ok((File::opened(handle), reply.directory, reply.size)),
        _ => Err(Error::NotFound),
    }
}

/// The file that a path leads to, and its size in bytes.
pub(crate) fn open_with_size(path: &str, write: bool) -> Result<(File, u64), Error> {
    let (file, directory, size) = open_any(path, write)?;
    if directory {
        file.close()?;
        return Err(Error::IsDirectory);
    }
    Ok((file, size))
}

/// Goes through the names in a directory, see [`list`].
#[derive(Debug)]
pub struct Directory {
    directory: File,
    position: u64,
}

impl Directory {
    /// The next name, or `None` behind the last one. The names "." and "..", which
    /// stand for the directory itself and for the one above it, are among them.
    pub fn next_name(&mut self) -> Result<Option<Text<255>>, Error> {
        let reply = self.directory.client()?.entry(self.position)?;
        if !reply.done {
            return Err(Error::Refused);
        }
        self.position = reply.next;
        Ok(reply.found.then_some(reply.name))
    }

    /// Tells the service that this program does not use the directory any more.
    pub fn close(self) -> Result<(), Error> {
        self.directory.close()
    }
}

/// Opens the directory that a path leads to, to go through its names.
pub fn list(path: &str) -> Result<Directory, Error> {
    let (directory, is_directory, _) = open_any(path, false)?;
    if !is_directory {
        directory.close()?;
        return Err(Error::NotDirectory);
    }
    Ok(Directory {
        directory,
        position: 0,
    })
}

/// Opens a file to write behind its end, and creates it if it is missing.
pub fn append(path: &str) -> Result<File, Error> {
    match open_any(path, true) {
        Ok((file, true, _)) => {
            file.close()?;
            Err(Error::IsDirectory)
        }
        Ok((mut file, false, size)) => {
            file.position = size;
            Ok(file)
        }
        Err(Error::NotFound) => create(path),
        Err(error) => Err(error),
    }
}

/// Creates an empty directory.
pub fn create_directory(path: &str) -> Result<(), Error> {
    let mut whole = [0; LONGEST_PATH];
    let path = Text::new(resolve(path, &mut whole)?).ok_or(Error::LongPath)?;
    if with_service(|service| service.create_directory(path))? {
        Ok(())
    } else {
        Err(Error::Refused)
    }
}

/// Removes a directory. This fails if it contains something, and as long as a
/// program has it open.
pub fn remove_directory(path: &str) -> Result<(), Error> {
    let mut whole = [0; LONGEST_PATH];
    let path = Text::new(resolve(path, &mut whole)?).ok_or(Error::LongPath)?;
    if with_service(|service| service.remove_directory(path))? {
        Ok(())
    } else {
        Err(Error::Refused)
    }
}

/// Gives a file or a directory another name, in the same directory or in another
/// one. This fails if the new name exists, and as long as a program has it open.
pub fn rename(from: &str, to: &str) -> Result<(), Error> {
    let (mut whole_from, mut whole_to) = ([0; LONGEST_PATH], [0; LONGEST_PATH]);
    let from = Text::new(resolve(from, &mut whole_from)?).ok_or(Error::LongPath)?;
    let to = Text::new(resolve(to, &mut whole_to)?).ok_or(Error::LongPath)?;
    if with_service(|service| service.rename(from, to))? {
        Ok(())
    } else {
        Err(Error::Refused)
    }
}

/// Removes a file. This fails as long as a program has it open.
pub fn remove(path: &str) -> Result<(), Error> {
    let mut whole = [0; LONGEST_PATH];
    let path = Text::new(resolve(path, &mut whole)?).ok_or(Error::LongPath)?;
    if with_service(|service| service.remove(path))? {
        Ok(())
    } else {
        Err(Error::Refused)
    }
}

/// Opens the file that a path leads to. A path such as "/notes/today" starts at the
/// top directory, one such as "today" in the current directory of the program. With
/// `write`, the program can also write to it.
pub fn open(path: &str, write: bool) -> Result<File, Error> {
    Ok(open_with_size(path, write)?.0)
}

/// Creates an empty file and opens it for writing. This fails if the name exists.
pub fn create(path: &str) -> Result<File, Error> {
    let mut whole = [0; LONGEST_PATH];
    let path = Text::new(resolve(path, &mut whole)?).ok_or(Error::LongPath)?;
    let reply = with_service(|service| service.create(path))?;
    match reply.file {
        Some(handle) if reply.done => Ok(File::opened(handle)),
        _ => Err(Error::Refused),
    }
}

/// Creates a pipe. Returns its end for reading and its end for writing: what is
/// written into the one comes out of the other, in the same order. Reading waits as
/// long as the pipe is empty, and returns 0 bytes when it is empty and the end for
/// writing is closed.
///
/// Closing an end closes it for every program that has it.
pub fn pipe() -> Result<(File, File), Error> {
    let service = pipes::Client::new(Channel::from(Handle::from_start(PIPE_SERVICE)));
    let reply = service.create();
    // The handle of the pipe service stays with this program.
    core::mem::forget(service);
    let reply = reply?;
    match (reply.reading, reply.writing) {
        (Some(reading), Some(writing)) if reply.done => {
            Ok((File::opened(reading), File::opened(writing)))
        }
        _ => Err(Error::Refused),
    }
}

/// Asks the input of the program, if it is the console, for a notification with
/// these bits into a channel whenever Ctrl+C is typed. Every other kind of input
/// refuses this.
pub fn watch_interrupt(channel: &Channel, bits: u64) -> Result<(), Error> {
    let input = console::Client::new(Channel::from(Handle::from_start(INPUT)));
    // Only a handle that may be given away can go into a message. The console gets
    // one that can do nothing but notify.
    let watcher = channel
        .handle()
        .copy(larix::Rights::NOTIFY | larix::Rights::GIVE);
    let done = watcher.map(|watcher| input.watch_interrupt(Some(watcher), bits));
    // The handle of the input stays with this program.
    core::mem::forget(input);
    match done?? {
        true => Ok(()),
        false => Err(Error::Refused),
    }
}

/// The channel that leads to the window service (D16), for a program that wants a
/// window. On a system without windows, every request through it fails.
pub fn window_service() -> Channel {
    Channel::from(Handle::from_start(WINDOW_SERVICE))
}

/// Asks the supervisor to end all programs and to switch the machine off. If that
/// works, this program is ended like all others.
pub fn shut_down() -> Result<(), Error> {
    let service = supervisor::Client::new(Channel::from(Handle::from_start(SUPERVISOR)));
    let done = service.shut_down();
    // The handle of the supervisor stays with this program.
    core::mem::forget(service);
    match done? {
        true => Ok(()),
        false => Err(Error::Refused),
    }
}

/// What is known about a running process.
#[derive(Clone, Copy, Debug)]
pub struct ProcessEntry {
    /// Every process gets its own number, in the order of their creation.
    pub number: u64,
    /// How urgent it is, from 1 to 31.
    pub priority: u8,
    /// How many bytes of memory are mapped into it.
    pub memory: u64,
    /// For how long it has used the CPU.
    pub time: core::time::Duration,
    /// The name of its program.
    pub name: Text<32>,
}

fn with_supervisor<T>(action: impl FnOnce(&supervisor::Client) -> T) -> T {
    let service = supervisor::Client::new(Channel::from(Handle::from_start(SUPERVISOR)));
    let result = action(&service);
    // The handle of the supervisor stays with this program.
    core::mem::forget(service);
    result
}

/// Tells about the running process with the lowest number that is higher than this
/// one, or returns `None` if there is none. A list of all processes starts with 0.
pub fn process_after(number: u64) -> Result<Option<ProcessEntry>, Error> {
    let reply = with_supervisor(|supervisor| supervisor.process(number))?;
    Ok(reply.found.then_some(ProcessEntry {
        number: reply.number,
        priority: reply.priority,
        memory: reply.memory,
        time: core::time::Duration::from_nanos(reply.time),
        name: reply.name,
    }))
}

/// Ends the process with a number, whatever it is doing.
pub fn end_process(number: u64) -> Result<(), Error> {
    match with_supervisor(|supervisor| supervisor.end_process(number))? {
        true => Ok(()),
        false => Err(Error::NotFound),
    }
}

fn with_console<T>(action: impl FnOnce(&console::Client) -> T) -> T {
    let input = console::Client::new(Channel::from(Handle::from_start(INPUT)));
    let result = action(&input);
    // The handle of the input stays with this program.
    core::mem::forget(input);
    result
}

/// Asks the input of the program, if it is the console, to hand out every key at
/// once and to show nothing, or to go back to whole lines. A program that draws the
/// whole screen by itself needs the first. Every other kind of input refuses this.
pub fn console_raw(raw: bool) -> Result<(), Error> {
    match with_console(|console| console.set_raw(raw))? {
        true => Ok(()),
        false => Err(Error::Refused),
    }
}

/// Takes the keys that were typed, without waiting for one. Returns how many bytes
/// there were, which can be 0. Only for an input that is the console.
pub fn take_keys(buffer: &mut [u8]) -> Result<usize, Error> {
    let wanted = buffer.len().min(LARGEST_PIECE);
    let reply = with_console(|console| console.take(wanted as u32))?;
    let data = reply.data.get(..reply.count as usize);
    let Some(data) = data.filter(|data| reply.done && data.len() <= wanted) else {
        return Err(Error::Refused);
    };
    buffer[..data.len()].copy_from_slice(data);
    Ok(data.len())
}
