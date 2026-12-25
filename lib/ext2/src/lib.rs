// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Reads disks in the ext2 format. Writing is not possible yet.
//!
//! The format divides the disk into blocks, and the blocks into groups. Each file and
//! each directory has an inode: a small record with its size and the numbers of the
//! blocks that hold its content. A directory is a file whose content is a list of names
//! with the numbers of their inodes. Two blocks at fixed places say where everything
//! else is: the superblock describes the whole disk, and a table behind it describes
//! each group.
//!
//! This code needs no operating system and no memory besides what it is given, so it
//! can be tested on any computer. It is written from the published description of the
//! format.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

#[cfg(test)]
mod tests;

/// A disk hands out its content in pieces of this size.
pub const SECTOR_SIZE: usize = 512;

/// Where the content of the disk comes from.
pub trait Disk {
    /// Reads a sector. Returns false if that is not possible.
    fn read(&mut self, sector: u64, data: &mut [u8; SECTOR_SIZE]) -> bool;
}

/// Why something on the disk cannot be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// The disk has not delivered a sector.
    Disk,
    /// The disk is not in the ext2 format.
    NotExt2,
    /// The disk uses something that this code cannot handle.
    Unsupported(&'static str),
    /// The disk contains values that contradict each other.
    Damaged(&'static str),
    /// A part of a path that has to be a directory is something else.
    NotADirectory,
}

/// The largest block that this code can handle. Most disks use this size or less.
const LARGEST_BLOCK: usize = 4096;

const SUPERBLOCK_SECTOR: u64 = 2;
const MARK: u16 = 0xef53;
const OLD_INODE_SIZE: u32 = 128;
const GROUP_ENTRY_SIZE: usize = 32;
const ROOT: u32 = 2;

/// Features that change how the disk has to be read. This code knows one of them:
/// entries of directories that say what kind of thing they name.
const KNOWN_FEATURES: u32 = 0x2;

const KIND_MASK: u16 = 0xf000;
const KIND_DIRECTORY: u16 = 0x4000;
const KIND_FILE: u16 = 0x8000;

/// An inode has room for 15 block numbers. The first 12 are blocks of content. The
/// next one is a block full of further numbers, and the one after that a block full
/// of numbers of such blocks.
const DIRECT_BLOCKS: u64 = 12;
const BLOCK_NUMBERS: usize = 15;

const LONGEST_NAME: usize = 255;
const ENTRY_HEADER: usize = 8;

fn u16_at(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([bytes[offset], bytes[offset + 1]])
}

fn u32_at(bytes: &[u8], offset: usize) -> u32 {
    u32::from(u16_at(bytes, offset)) | u32::from(u16_at(bytes, offset + 2)) << 16
}

/// What a file or a directory is, apart from its name and its content.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Inode {
    kind: u16,
    /// The size of the content in bytes.
    pub size: u64,
    blocks: [u32; BLOCK_NUMBERS],
}

impl Inode {
    /// Whether it is a directory.
    pub fn is_directory(&self) -> bool {
        self.kind == KIND_DIRECTORY
    }

    /// Whether it is a normal file.
    pub fn is_file(&self) -> bool {
        self.kind == KIND_FILE
    }
}

/// A name in a directory.
#[derive(Clone, Copy, Debug)]
pub struct Entry {
    /// The number of the inode that the name stands for.
    pub inode: u32,
    name: [u8; LONGEST_NAME],
    name_length: usize,
}

impl Entry {
    /// The name. It can contain any bytes except for a slash and 0.
    pub fn name(&self) -> &[u8] {
        &self.name[..self.name_length]
    }
}

/// A disk in the ext2 format.
#[derive(Debug)]
pub struct Volume<D> {
    disk: D,
    block_size: usize,
    block_count: u32,
    first_block: u32,
    inode_count: u32,
    inodes_per_group: u32,
    inode_size: u32,
    /// The block that was read last, to avoid reading it again right away.
    loaded: [u8; LARGEST_BLOCK],
    loaded_number: Option<u32>,
}

impl<D: Disk> Volume<D> {
    /// Reads the superblock and checks that this code can handle the disk.
    pub fn open(mut disk: D) -> Result<Volume<D>, Error> {
        let mut superblock = [0; 2 * SECTOR_SIZE];
        for (i, sector) in superblock.as_chunks_mut().0.iter_mut().enumerate() {
            if !disk.read(SUPERBLOCK_SECTOR + i as u64, sector) {
                return Err(Error::Disk);
            }
        }
        if u16_at(&superblock, 56) != MARK {
            return Err(Error::NotExt2);
        }
        let block_size = 1024_usize
            .checked_shl(u32_at(&superblock, 24))
            .filter(|&size| size <= LARGEST_BLOCK)
            .ok_or(Error::Unsupported("blocks of this size"))?;
        let newer_version = u32_at(&superblock, 76) >= 1;
        if newer_version && u32_at(&superblock, 96) & !KNOWN_FEATURES != 0 {
            return Err(Error::Unsupported("a feature of the disk"));
        }
        let volume = Volume {
            disk,
            block_size,
            block_count: u32_at(&superblock, 4),
            first_block: u32_at(&superblock, 20),
            inode_count: u32_at(&superblock, 0),
            inodes_per_group: u32_at(&superblock, 40),
            inode_size: if newer_version {
                u16_at(&superblock, 88).into()
            } else {
                OLD_INODE_SIZE
            },
            loaded: [0; LARGEST_BLOCK],
            loaded_number: None,
        };
        let inode_fits = volume.inode_size >= OLD_INODE_SIZE
            && volume.inode_size as usize <= block_size
            && volume.inode_size.is_power_of_two();
        if !inode_fits || volume.inodes_per_group == 0 {
            return Err(Error::Damaged("the superblock"));
        }
        Ok(volume)
    }

    /// Returns the content of a block. It stays valid until the next block is read.
    fn block(&mut self, number: u32) -> Result<&[u8], Error> {
        if number >= self.block_count {
            return Err(Error::Damaged("a block number behind the end of the disk"));
        }
        if self.loaded_number != Some(number) {
            self.loaded_number = None;
            let sectors = self.block_size / SECTOR_SIZE;
            let first = u64::from(number) * sectors as u64;
            let chunks = self.loaded.as_chunks_mut().0.iter_mut().take(sectors);
            for (i, sector) in chunks.enumerate() {
                if !self.disk.read(first + i as u64, sector) {
                    return Err(Error::Disk);
                }
            }
            self.loaded_number = Some(number);
        }
        Ok(&self.loaded[..self.block_size])
    }

    /// Reads the inode with this number. The first one has the number 1.
    pub fn inode(&mut self, number: u32) -> Result<Inode, Error> {
        if number == 0 || number > self.inode_count {
            return Err(Error::Damaged("an inode number that does not exist"));
        }
        let group = (number - 1) / self.inodes_per_group;
        let index = (number - 1) % self.inodes_per_group;

        // The table of the groups starts in the block behind the superblock. The entry
        // of a group says where the inodes of that group are.
        let entry = group as usize * GROUP_ENTRY_SIZE;
        let table_block = self.first_block + 1 + (entry / self.block_size) as u32;
        let entry_in_block = entry % self.block_size;
        let inodes_start = u32_at(self.block(table_block)?, entry_in_block + 8);

        let position = index as usize * self.inode_size as usize;
        let within = position % self.block_size;
        let block = self.block(inodes_start + (position / self.block_size) as u32)?;
        let raw = &block[within..within + OLD_INODE_SIZE as usize];
        let kind = u16_at(raw, 0) & KIND_MASK;
        let mut size = u64::from(u32_at(raw, 4));
        if kind == KIND_FILE {
            size |= u64::from(u32_at(raw, 108)) << 32;
        }
        let mut blocks = [0; BLOCK_NUMBERS];
        for (i, block) in blocks.iter_mut().enumerate() {
            *block = u32_at(raw, 40 + 4 * i);
        }
        Ok(Inode { kind, size, blocks })
    }

    /// Takes one number out of a block full of block numbers.
    fn number_in(&mut self, block: u32, index: u64) -> Result<u32, Error> {
        if block == 0 {
            return Ok(0);
        }
        Ok(u32_at(self.block(block)?, index as usize * 4))
    }

    /// Returns the number of the block that holds a part of the content, counted in
    /// blocks from the start. 0 means that this part was never written and reads as
    /// zeros.
    fn content_block(&mut self, inode: &Inode, index: u64) -> Result<u32, Error> {
        let per_block = (self.block_size / 4) as u64;
        if index < DIRECT_BLOCKS {
            return Ok(inode.blocks[index as usize]);
        }
        let index = index - DIRECT_BLOCKS;
        if index < per_block {
            return self.number_in(inode.blocks[12], index);
        }
        let index = index - per_block;
        if index < per_block * per_block {
            let middle = self.number_in(inode.blocks[13], index / per_block)?;
            return self.number_in(middle, index % per_block);
        }
        Err(Error::Unsupported("a file this large"))
    }

    /// Copies a part of the content of a file or directory. Returns how many bytes
    /// there were, which is less than asked for at the end of the content.
    pub fn read(&mut self, inode: &Inode, offset: u64, data: &mut [u8]) -> Result<usize, Error> {
        let mut done = 0;
        while done < data.len() && offset + (done as u64) < inode.size {
            let position = offset + done as u64;
            let within = (position % self.block_size as u64) as usize;
            let left_in_file = usize::try_from(inode.size - position).unwrap_or(usize::MAX);
            let count = (self.block_size - within)
                .min(data.len() - done)
                .min(left_in_file);
            let target = &mut data[done..done + count];
            match self.content_block(inode, position / self.block_size as u64)? {
                0 => target.fill(0),
                block => target.copy_from_slice(&self.block(block)?[within..within + count]),
            }
            done += count;
        }
        Ok(done)
    }

    /// Returns the entry of a directory at a position in its content, and the position
    /// of the one behind it. Returns `None` at the end. A listing starts at position 0.
    pub fn entry(
        &mut self,
        directory: &Inode,
        position: u64,
    ) -> Result<Option<(Entry, u64)>, Error> {
        if !directory.is_directory() {
            return Err(Error::NotADirectory);
        }
        let mut position = position;
        loop {
            let mut header = [0; ENTRY_HEADER];
            if self.read(directory, position, &mut header)? < ENTRY_HEADER {
                return Ok(None);
            }
            // An entry says how far it is to the next one. Unused room belongs to the
            // entry in front of it.
            let length = u64::from(u16_at(&header, 4));
            let name_length = usize::from(header[6]);
            if length < ENTRY_HEADER as u64 || name_length as u64 > length - ENTRY_HEADER as u64 {
                return Err(Error::Damaged("an entry of a directory"));
            }
            let mut entry = Entry {
                inode: u32_at(&header, 0),
                name: [0; LONGEST_NAME],
                name_length,
            };
            let name_position = position + ENTRY_HEADER as u64;
            position += length;
            // An entry without an inode is one that was deleted.
            if entry.inode != 0 {
                self.read(directory, name_position, &mut entry.name[..name_length])?;
                return Ok(Some((entry, position)));
            }
        }
    }

    /// Looks for a name in a directory. Returns the number of its inode.
    pub fn lookup(&mut self, directory: &Inode, name: &[u8]) -> Result<Option<u32>, Error> {
        let mut position = 0;
        while let Some((entry, next)) = self.entry(directory, position)? {
            if entry.name() == name {
                return Ok(Some(entry.inode));
            }
            position = next;
        }
        Ok(None)
    }

    /// Follows a path from the top directory, such as `/notes/today`. Returns the
    /// inode at its end, or `None` if a name in it does not exist.
    pub fn find(&mut self, path: &str) -> Result<Option<Inode>, Error> {
        let mut inode = self.inode(ROOT)?;
        for name in path.split('/').filter(|name| !name.is_empty()) {
            let Some(number) = self.lookup(&inode, name.as_bytes())? else {
                return Ok(None);
            };
            inode = self.inode(number)?;
        }
        Ok(Some(inode))
    }
}
