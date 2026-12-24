// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

use crate::interface::{HANDLE_FILE_LIST, LONGEST_NAME, MOST_FILES};
use crate::{Error, Handle, Mapping, Memory};

// The layout of `struct file_list` of the kernel: the number of files, and then for
// each one its name, its size and the number of its handle.
const COUNT_SIZE: usize = 8;
const NAME_SIZE: usize = LONGEST_NAME + 1;
const ENTRY_SIZE: usize = NAME_SIZE + 8 + 8;
const LIST_SIZE: usize = COUNT_SIZE + MOST_FILES * ENTRY_SIZE;

/// A file that the boot loader has loaded together with the kernel.
#[derive(Debug)]
pub struct BootFile {
    name: [u8; LONGEST_NAME],
    name_length: usize,
    size: usize,
    memory: Memory,
}

impl BootFile {
    /// The name of the file, without its folder.
    pub fn name(&self) -> &str {
        core::str::from_utf8(&self.name[..self.name_length]).unwrap_or("?")
    }

    /// The size in bytes.
    pub fn size(&self) -> usize {
        self.size
    }

    /// The content, only for reading.
    pub fn memory(&self) -> &Memory {
        &self.memory
    }
}

/// Goes through the files of the boot loader, see [`boot_files`].
#[derive(Debug)]
pub struct BootFiles {
    list: Mapping,
    count: usize,
    next: usize,
}

/// The files that the boot loader has loaded, except for the running program itself.
/// Only the first program of the system has them, and it can ask for them once.
pub fn boot_files() -> Result<BootFiles, Error> {
    let memory = Memory::from(Handle::from_start(HANDLE_FILE_LIST));
    let list = memory.map(LIST_SIZE)?;
    let mut count = [0; COUNT_SIZE];
    list.read_bytes(0, &mut count);
    Ok(BootFiles {
        list,
        count: usize::try_from(u64::from_le_bytes(count)).map_or(MOST_FILES, |n| n.min(MOST_FILES)),
        next: 0,
    })
}

impl Iterator for BootFiles {
    type Item = BootFile;

    fn next(&mut self) -> Option<BootFile> {
        if self.next == self.count {
            return None;
        }
        let mut entry = [0; ENTRY_SIZE];
        self.list
            .read_bytes(COUNT_SIZE + self.next * ENTRY_SIZE, &mut entry);
        self.next += 1;

        let (name_part, numbers) = entry.split_at(NAME_SIZE);
        let (size, handle) = numbers.split_at(8);
        let mut name = [0; LONGEST_NAME];
        name.copy_from_slice(&name_part[..LONGEST_NAME]);
        Some(BootFile {
            name,
            // The name ends at the first zero.
            name_length: name
                .iter()
                .position(|&byte| byte == 0)
                .unwrap_or(LONGEST_NAME),
            size: u64::from_le_bytes(size.try_into().ok()?) as usize,
            memory: Memory::from(Handle::from_start(u64::from_le_bytes(
                handle.try_into().ok()?,
            ))),
        })
    }
}
