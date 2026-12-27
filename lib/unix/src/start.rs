// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

use larix::{Channel, Handle, Memory, Process, Program, Rights};

use crate::directory::{LONGEST_PATH, current_directory};
use crate::file::{FILE_SERVICE, PIPE_SERVICE, SUPERVISOR, WINDOW_SERVICE, open_with_size};
use crate::{Error, File};

/// The kernel keeps at most this many bytes of the name of a process.
const LONGEST_NAME: usize = 31;

/// Reads a whole file into new memory.
fn load(file: &mut File, size: usize) -> Result<Memory, Error> {
    let memory = Memory::create(size)?;
    let mut content = memory.map_writable(size)?;
    let mut offset = 0;
    while offset < size {
        let mut piece = [0; 1000];
        let wanted = piece.len().min(size - offset);
        let count = file.read(&mut piece[..wanted])?;
        // The file has become shorter in the meantime.
        if count == 0 {
            return Err(Error::Refused);
        }
        content.write_bytes(offset, &piece[..count]);
        offset += count;
    }
    Ok(memory)
}

/// Starts the program in a file, such as "/bin/ls". The new program gets these
/// arguments, of which the first one is by convention its own name, and these three
/// files as its input, its output and its place for errors. It reaches the same file
/// service, the same pipe service and the same window service as this program, and
/// starts in the current directory of this program.
///
/// Returns the process, to wait for its end or to end it.
pub fn start(
    path: &str,
    arguments: &[&str],
    input: &File,
    output: &File,
    errors: &File,
) -> Result<Process, Error> {
    let (mut file, size) = open_with_size(path, false)?;
    let size = usize::try_from(size).map_err(|_| Error::Refused)?;
    let memory = load(&mut file, size);
    file.close()?;
    let memory = memory?;

    let name = path.rsplit('/').next().unwrap_or(path);
    let mut end = name.len().min(LONGEST_NAME);
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    let mut program = Program::load(&name[..end], &memory, size)?;
    // The new program expects its handles in this order.
    let rights = Rights::CALL | Rights::GIVE;
    for file in [input, output, errors] {
        program.process().give(file.channel()?.handle(), rights)?;
    }
    // The handles of the two services stay with this program.
    let files = Channel::from(Handle::from_start(FILE_SERVICE));
    let given = program.process().give(files.handle(), rights);
    core::mem::forget(files);
    given?;
    // A system without the pipe service has no handle for it. The new program then
    // gets none either, and cannot create pipes.
    // The same goes for the supervisor, which is asked to switch the machine off,
    // and for the window service.
    for place in [PIPE_SERVICE, SUPERVISOR, WINDOW_SERVICE] {
        let service = Channel::from(Handle::from_start(place));
        let given = program.process().give(service.handle(), rights);
        core::mem::forget(service);
        if given.is_err() {
            break;
        }
    }
    let mut directory = [0; LONGEST_PATH];
    program.set_arguments(current_directory(&mut directory), arguments)?;
    Ok(program.start()?)
}
