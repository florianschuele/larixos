// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Reads disks in the ext2 format, writes into the files on them, and creates and
//! removes files and directories.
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

    /// Writes a sector. Returns false if that is not possible. When it returns true,
    /// the data is safe.
    fn write(&mut self, sector: u64, data: &[u8; SECTOR_SIZE]) -> bool;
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
    /// Something that has to be a normal file is something else.
    NotAFile,
    /// The disk has no free block left, or no free inode.
    Full,
    /// The name is in the directory already.
    Exists,
    /// The name is not in the directory.
    Missing,
    /// The name is empty, too long, contains a slash or a 0, or is one of the two
    /// names that every directory has.
    BadName,
    /// The directory still contains something.
    NotEmpty,
    /// A directory cannot move into itself or into a directory inside of it.
    IntoItself,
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
const ENTRIES_WITH_KINDS: u32 = 0x2;

/// Features that only matter for writing. This code knows two of them: copies of the
/// superblock in a few groups only, and files of 2 GiB and more.
const KNOWN_WRITE_FEATURES: u32 = 0x3;
const LARGE_FILES: u32 = 0x2;

/// The largest file on a disk without the feature for large files.
const LARGEST_SMALL_FILE: u64 = 0x7fff_ffff;

/// The superblock starts at this byte of the disk, whatever the size of the blocks is.
const SUPERBLOCK_POSITION: usize = 1024;

const KIND_MASK: u16 = 0xf000;
const KIND_DIRECTORY: u16 = 0x4000;
const KIND_FILE: u16 = 0x8000;

/// A new file can be read by everybody and written by its owner.
const NEW_FILE: u16 = KIND_FILE | 0o644;

/// A new directory can be read by everybody and changed by its owner.
const NEW_DIRECTORY: u16 = KIND_DIRECTORY | 0o755;

/// What an entry of a directory says about the kind of thing it names, on disks with
/// that feature.
const ENTRY_OF_FILE: u8 = 1;
const ENTRY_OF_DIRECTORY: u8 = 2;

/// A directory cannot contain more directories than this, because each of them
/// counts as a name of it.
const MOST_LINKS: u16 = 32000;

/// Where the entry of a group counts its directories.
const DIRECTORIES_AT: usize = 16;

/// A mark at a directory: it has an index that finds names faster. This code does not
/// keep such an index up to date, so it removes the mark when it changes a directory.
const HAS_INDEX: u32 = 0x1000;

/// An inode has room for 15 block numbers. The first 12 are blocks of content. The
/// next one is a block full of further numbers, and the one after that a block full
/// of numbers of such blocks.
const DIRECT_BLOCKS: u64 = 12;
const BLOCK_NUMBERS: usize = 15;

const LONGEST_NAME: usize = 255;

/// A directory this deep inside of others is taken for damaged.
const DEEPEST: usize = 256;
const ENTRY_HEADER: usize = 8;

fn u16_at(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([bytes[offset], bytes[offset + 1]])
}

fn u32_at(bytes: &[u8], offset: usize) -> u32 {
    u32::from(u16_at(bytes, offset)) | u32::from(u16_at(bytes, offset + 2)) << 16
}

fn put_u16(bytes: &mut [u8], offset: usize, value: u16) {
    bytes[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
}

fn put_u32(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

/// What a file or a directory is, apart from its name and its content.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Inode {
    /// Its number on the disk.
    number: u32,
    kind: u16,
    /// The size of the content in bytes.
    pub size: u64,
    /// How much of the disk it uses, in sectors. This includes the blocks full of
    /// block numbers.
    sectors: u32,
    /// How many names stand for it.
    links: u16,
    blocks: [u32; BLOCK_NUMBERS],
}

/// The two things that a disk hands out and counts: blocks and inodes. Each group has
/// a block of bits for each of them, in which a 1 means "used".
#[derive(Clone, Copy)]
enum Pool {
    Blocks,
    Inodes,
}

impl Pool {
    /// Where the entry of a group has the number of the block of bits.
    fn bits_at(self) -> usize {
        match self {
            Pool::Blocks => 0,
            Pool::Inodes => 4,
        }
    }

    /// Where the entry of a group counts the free ones.
    fn free_in_group_at(self) -> usize {
        match self {
            Pool::Blocks => 12,
            Pool::Inodes => 14,
        }
    }

    /// Where the superblock counts the free ones.
    fn free_on_disk_at(self) -> usize {
        match self {
            Pool::Blocks => 12,
            Pool::Inodes => 16,
        }
    }
}

/// How much room an entry of a directory needs for a name of this length. Entries
/// start at multiples of 4.
fn entry_size(name_length: usize) -> usize {
    (ENTRY_HEADER + name_length + 3) & !3
}

impl Inode {
    /// Its number on the disk, which is the same for all names of a file.
    pub fn number(&self) -> u32 {
        self.number
    }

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
    blocks_per_group: u32,
    /// Whether the disk has no feature that this code would break by writing.
    writable: bool,
    large_files: bool,
    /// Whether the entries of directories say what kind of thing they name.
    entries_with_kinds: bool,
    /// The groups in which the search for a free block and a free inode starts.
    search_group: [u32; 2],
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
        let write_features = if newer_version {
            u32_at(&superblock, 100)
        } else {
            0
        };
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
            blocks_per_group: u32_at(&superblock, 32),
            writable: write_features & !KNOWN_WRITE_FEATURES == 0,
            large_files: write_features & LARGE_FILES != 0,
            entries_with_kinds: newer_version && u32_at(&superblock, 96) & ENTRIES_WITH_KINDS != 0,
            search_group: [0; 2],
            loaded: [0; LARGEST_BLOCK],
            loaded_number: None,
        };
        let inode_fits = volume.inode_size >= OLD_INODE_SIZE
            && volume.inode_size as usize <= block_size
            && volume.inode_size.is_power_of_two();
        // The blocks and the inodes of a group are marked as used or free in one block
        // of bits each.
        let fits = |per_group: u32| per_group != 0 && per_group as usize <= 8 * block_size;
        if !inode_fits || !fits(volume.blocks_per_group) || !fits(volume.inodes_per_group) {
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

    /// Returns where the entry of a group is in the table of the groups: the block and
    /// the place in it. The table starts in the block behind the superblock.
    fn group_entry(&self, group: u32) -> (u32, usize) {
        let entry = group as usize * GROUP_ENTRY_SIZE;
        let block = self.first_block + 1 + (entry / self.block_size) as u32;
        (block, entry % self.block_size)
    }

    /// Returns where the inode with this number is: the block and the place in it.
    /// The first inode has the number 1.
    fn inode_place(&mut self, number: u32) -> Result<(u32, usize), Error> {
        if number == 0 || number > self.inode_count {
            return Err(Error::Damaged("an inode number that does not exist"));
        }
        let group = (number - 1) / self.inodes_per_group;
        let index = (number - 1) % self.inodes_per_group;

        // The entry of a group says where the inodes of that group are.
        let (table_block, entry) = self.group_entry(group);
        let inodes_start = u32_at(self.block(table_block)?, entry + 8);

        let position = index as usize * self.inode_size as usize;
        let block = inodes_start + (position / self.block_size) as u32;
        Ok((block, position % self.block_size))
    }

    /// Reads the inode with this number.
    pub fn inode(&mut self, number: u32) -> Result<Inode, Error> {
        let (block, within) = self.inode_place(number)?;
        let raw = &self.block(block)?[within..within + OLD_INODE_SIZE as usize];
        let kind = u16_at(raw, 0) & KIND_MASK;
        let mut size = u64::from(u32_at(raw, 4));
        if kind == KIND_FILE {
            size |= u64::from(u32_at(raw, 108)) << 32;
        }
        let mut blocks = [0; BLOCK_NUMBERS];
        for (i, block) in blocks.iter_mut().enumerate() {
            *block = u32_at(raw, 40 + 4 * i);
        }
        Ok(Inode {
            number,
            kind,
            size,
            sectors: u32_at(raw, 28),
            links: u16_at(raw, 26),
            blocks,
        })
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

    /// Changes a block and writes it to the disk. With `keep`, the change starts from
    /// what the block contains, otherwise from zeros.
    fn change(
        &mut self,
        number: u32,
        keep: bool,
        change: impl FnOnce(&mut [u8]),
    ) -> Result<(), Error> {
        if keep {
            self.block(number)?;
        } else if number >= self.block_count {
            return Err(Error::Damaged("a block number behind the end of the disk"));
        } else {
            self.loaded.fill(0);
        }
        // Until the disk has the block, nobody may take it for the content of the disk.
        self.loaded_number = None;
        change(&mut self.loaded[..self.block_size]);
        let sectors = self.block_size / SECTOR_SIZE;
        let first = u64::from(number) * sectors as u64;
        for (i, sector) in self.loaded.as_chunks().0.iter().take(sectors).enumerate() {
            if !self.disk.write(first + i as u64, sector) {
                return Err(Error::Disk);
            }
        }
        self.loaded_number = Some(number);
        Ok(())
    }

    /// Marks a block or an inode as used or as free, and counts it. `index` counts
    /// from 0 over the whole disk.
    fn mark(&mut self, pool: Pool, index: u32, used: bool) -> Result<(), Error> {
        let per_group = match pool {
            Pool::Blocks => self.blocks_per_group,
            Pool::Inodes => self.inodes_per_group,
        };
        let bit = (index % per_group) as usize;
        let (table_block, entry) = self.group_entry(index / per_group);
        let bits_block = u32_at(self.block(table_block)?, entry + pool.bits_at());
        let mask = 1 << (bit % 8);
        if (self.block(bits_block)?[bit / 8] & mask != 0) == used {
            return Err(Error::Damaged("the marks for what is used"));
        }
        self.change(bits_block, true, |bits| bits[bit / 8] ^= mask)?;

        // The disk also counts what is free, in the group and as a whole.
        let step = |free: u32| {
            if used {
                free.saturating_sub(1)
            } else {
                free.saturating_add(1)
            }
        };
        let within = entry + pool.free_in_group_at();
        self.change(table_block, true, |table| {
            let free = step(u16_at(table, within).into());
            put_u16(table, within, free.try_into().unwrap_or(u16::MAX));
        })?;
        let block = (SUPERBLOCK_POSITION / self.block_size) as u32;
        let within = SUPERBLOCK_POSITION % self.block_size + pool.free_on_disk_at();
        self.change(block, true, |superblock| {
            put_u32(superblock, within, step(u32_at(superblock, within)));
        })
    }

    /// Takes a free block or a free inode and marks it as used. Returns its index,
    /// counted from 0 over the whole disk.
    fn take(&mut self, pool: Pool) -> Result<u32, Error> {
        let (all, per_group) = match pool {
            Pool::Blocks => (
                self.block_count.saturating_sub(self.first_block),
                self.blocks_per_group,
            ),
            Pool::Inodes => (self.inode_count, self.inodes_per_group),
        };
        let groups = all.div_ceil(per_group);
        for _ in 0..groups {
            let group = self.search_group[pool as usize] % groups;
            let (table_block, entry) = self.group_entry(group);
            let bits_block = u32_at(self.block(table_block)?, entry + pool.bits_at());

            // The last group can be shorter than the others.
            let size = (all - group * per_group).min(per_group) as usize;
            let bits = self.block(bits_block)?;
            let found = (0..size).find(|bit| bits[bit / 8] & (1 << (bit % 8)) == 0);
            if let Some(bit) = found {
                let index = group * per_group + bit as u32;
                self.mark(pool, index, true)?;
                return Ok(index);
            }
            self.search_group[pool as usize] = (group + 1) % groups;
        }
        Err(Error::Full)
    }

    /// Gives a block back.
    fn free_block(&mut self, block: u32) -> Result<(), Error> {
        if block < self.first_block || block >= self.block_count {
            return Err(Error::Damaged("a block number behind the end of the disk"));
        }
        let index = block - self.first_block;
        // The search for a free block finds it again.
        self.search_group[Pool::Blocks as usize] = index / self.blocks_per_group;
        self.mark(Pool::Blocks, index, false)
    }

    /// Takes a free block for an inode. A block that will hold block numbers starts
    /// as zeros, which means that it has no numbers yet.
    fn new_block(&mut self, inode: &mut Inode, for_numbers: bool) -> Result<u32, Error> {
        let block = self.first_block + self.take(Pool::Blocks)?;
        inode.sectors += (self.block_size / SECTOR_SIZE) as u32;
        if for_numbers {
            self.change(block, false, |_| ())?;
        }
        Ok(block)
    }

    /// Returns one of the block numbers in the inode, and whether the block is new.
    /// A place without a block gets one.
    fn block_in_inode(
        &mut self,
        inode: &mut Inode,
        place: usize,
        for_numbers: bool,
    ) -> Result<(u32, bool), Error> {
        if inode.blocks[place] != 0 {
            return Ok((inode.blocks[place], false));
        }
        inode.blocks[place] = self.new_block(inode, for_numbers)?;
        Ok((inode.blocks[place], true))
    }

    /// Does the same for a number in a block full of block numbers.
    fn block_in_table(
        &mut self,
        inode: &mut Inode,
        table: u32,
        index: u64,
        for_numbers: bool,
    ) -> Result<(u32, bool), Error> {
        let existing = u32_at(self.block(table)?, index as usize * 4);
        if existing != 0 {
            return Ok((existing, false));
        }
        let block = self.new_block(inode, for_numbers)?;
        self.change(table, true, |table| {
            put_u32(table, index as usize * 4, block);
        })?;
        Ok((block, true))
    }

    /// Like `content_block`, but a part without a block gets one. Also returns
    /// whether the block is new. A new block still has the content of its last use.
    fn content_block_for_writing(
        &mut self,
        inode: &mut Inode,
        index: u64,
    ) -> Result<(u32, bool), Error> {
        let per_block = (self.block_size / 4) as u64;
        if index < DIRECT_BLOCKS {
            return self.block_in_inode(inode, index as usize, false);
        }
        let index = index - DIRECT_BLOCKS;
        if index < per_block {
            let (table, _) = self.block_in_inode(inode, 12, true)?;
            return self.block_in_table(inode, table, index, false);
        }
        let index = index - per_block;
        if index < per_block * per_block {
            let (top, _) = self.block_in_inode(inode, 13, true)?;
            let (middle, _) = self.block_in_table(inode, top, index / per_block, true)?;
            return self.block_in_table(inode, middle, index % per_block, false);
        }
        Err(Error::Unsupported("a file this large"))
    }

    /// The size that a file cannot exceed.
    fn largest_file(&self) -> u64 {
        let per_block = (self.block_size / 4) as u64;
        let largest = (DIRECT_BLOCKS + per_block + per_block * per_block) * self.block_size as u64;
        if self.large_files {
            largest
        } else {
            largest.min(LARGEST_SMALL_FILE)
        }
    }

    /// Writes the content and changes the inode in memory only.
    fn write_content(&mut self, inode: &mut Inode, offset: u64, data: &[u8]) -> Result<(), Error> {
        let mut done = 0;
        while done < data.len() {
            let position = offset + done as u64;
            let within = (position % self.block_size as u64) as usize;
            let count = (self.block_size - within).min(data.len() - done);
            let (block, new) =
                self.content_block_for_writing(inode, position / self.block_size as u64)?;
            // The rest of a new block is zeros, not what the block contained before.
            let keep = !new && count < self.block_size;
            self.change(block, keep, |content| {
                content[within..within + count].copy_from_slice(&data[done..done + count]);
            })?;
            done += count;
            inode.size = inode.size.max(position + count as u64);
        }
        Ok(())
    }

    /// Writes the parts of an inode that writing changes.
    fn store_inode(&mut self, inode: &Inode) -> Result<(), Error> {
        let (block, within) = self.inode_place(inode.number)?;
        self.change(block, true, |content| {
            let raw = &mut content[within..within + OLD_INODE_SIZE as usize];
            put_u32(raw, 4, inode.size as u32);
            // Only files have a size of more than 32 bits.
            if inode.is_file() {
                put_u32(raw, 108, (inode.size >> 32) as u32);
            }
            put_u16(raw, 26, inode.links);
            put_u32(raw, 28, inode.sectors);
            for (i, block) in inode.blocks.iter().enumerate() {
                put_u32(raw, 40 + 4 * i, *block);
            }
        })
    }

    /// Writes into a file, at any position. The file grows if the data ends behind
    /// its end, and a part that is skipped reads as zeros. `inode` is changed to what
    /// is on the disk afterwards.
    ///
    /// The order on the disk is: mark a block as used, write the content, write the
    /// inode. If the machine stops in between, blocks can stay marked as used that
    /// belong to no file, but no file points to a block that is free.
    ///
    /// If this fails, the part of the data that was written stays in the file.
    pub fn write(&mut self, inode: &mut Inode, offset: u64, data: &[u8]) -> Result<(), Error> {
        if !inode.is_file() {
            return Err(Error::NotAFile);
        }
        if !self.writable {
            return Err(Error::Unsupported("writing with a feature of the disk"));
        }
        let fits = offset
            .checked_add(data.len() as u64)
            .is_some_and(|end| end <= self.largest_file());
        if !fits {
            return Err(Error::Unsupported("a file this large"));
        }
        let written = self.write_content(inode, offset, data);
        let stored = self.store_inode(inode);
        written.and(stored)
    }

    /// Looks through the entries in one block of a directory. For each entry, `check`
    /// gets its place in the block, the place of the entry in front of it, and the
    /// block. Returns the first value that `check` returns.
    fn search_entries<T>(
        &mut self,
        block: u32,
        mut check: impl FnMut(usize, Option<usize>, &[u8]) -> Option<T>,
    ) -> Result<Option<T>, Error> {
        let content = self.block(block)?;
        let mut place = 0;
        let mut before = None;
        while place < content.len() {
            let length = usize::from(u16_at(content, place + 4));
            let name_length = usize::from(content[place + 6]);
            if length < entry_size(name_length) || length % 4 != 0 || place + length > content.len()
            {
                return Err(Error::Damaged("an entry of a directory"));
            }
            if let Some(value) = check(place, before, content) {
                return Ok(Some(value));
            }
            before = Some(place);
            place += length;
        }
        Ok(None)
    }

    /// Returns the block that holds a part of a directory. Directories have no parts
    /// that were never written.
    fn directory_block(&mut self, directory: &Inode, index: u64) -> Result<u32, Error> {
        match self.content_block(directory, index)? {
            0 => Err(Error::Damaged("a directory with a part that is missing")),
            block => Ok(block),
        }
    }

    /// Adds a name to a directory.
    fn add_entry(
        &mut self,
        directory: &mut Inode,
        name: &[u8],
        inode: u32,
        kind: u8,
    ) -> Result<(), Error> {
        let needed = entry_size(name.len());
        let kind = if self.entries_with_kinds { kind } else { 0 };
        let fill = |entry: &mut [u8], length: usize| {
            put_u32(entry, 0, inode);
            put_u16(entry, 4, length as u16);
            entry[6] = name.len() as u8;
            entry[7] = kind;
            entry[ENTRY_HEADER..ENTRY_HEADER + name.len()].copy_from_slice(name);
        };

        // An entry reaches up to the next one. If it is longer than it has to be, or
        // if it is not in use, the new entry fits behind it or into it.
        let block_count = directory.size / self.block_size as u64;
        for index in 0..block_count {
            let block = self.directory_block(directory, index)?;
            let room = self.search_entries(block, |place, _, content| {
                let length = usize::from(u16_at(content, place + 4));
                let used = match u32_at(content, place) {
                    0 => 0,
                    _ => entry_size(content[place + 6].into()),
                };
                (length - used >= needed).then_some((place, used, length))
            })?;
            if let Some((place, used, length)) = room {
                return self.change(block, true, |content| {
                    if used != 0 {
                        put_u16(content, place + 4, used as u16);
                    }
                    fill(&mut content[place + used..], length - used);
                });
            }
        }

        // Otherwise the directory grows by a block, which the new entry fills.
        let (block, _) = self.content_block_for_writing(directory, block_count)?;
        let length = self.block_size;
        self.change(block, false, |content| fill(content, length))?;
        directory.size += self.block_size as u64;
        self.store_inode(directory)
    }

    /// Takes a name out of a directory. Returns the number of its inode, or `None` if
    /// the name is not there.
    fn remove_entry(&mut self, directory: &Inode, name: &[u8]) -> Result<Option<u32>, Error> {
        for index in 0..directory.size / self.block_size as u64 {
            let block = self.directory_block(directory, index)?;
            let found = self.search_entries(block, |place, before, content| {
                let inode = u32_at(content, place);
                let name_length = usize::from(content[place + 6]);
                let its_name = &content[place + ENTRY_HEADER..place + ENTRY_HEADER + name_length];
                (inode != 0 && its_name == name).then_some((place, before, inode))
            })?;
            if let Some((place, before, inode)) = found {
                self.change(block, true, |content| match before {
                    // The entry in front of it takes over its room.
                    Some(before) => {
                        let sum = u16_at(content, before + 4) + u16_at(content, place + 4);
                        put_u16(content, before + 4, sum);
                    }
                    // The first entry of a block stays, as one that is not in use.
                    None => put_u32(content, place, 0),
                })?;
                return Ok(Some(inode));
            }
        }
        Ok(None)
    }

    /// Checks a directory and a name before the directory is changed, and removes the
    /// mark for an index from the directory.
    fn prepare_change(&mut self, directory: &Inode, name: &[u8]) -> Result<(), Error> {
        if !directory.is_directory() {
            return Err(Error::NotADirectory);
        }
        if !self.writable {
            return Err(Error::Unsupported("writing with a feature of the disk"));
        }
        if name.is_empty()
            || name.len() > LONGEST_NAME
            || name.contains(&b'/')
            || name.contains(&0)
            || name == b"."
            || name == b".."
        {
            return Err(Error::BadName);
        }
        let (block, within) = self.inode_place(directory.number)?;
        let flags = u32_at(self.block(block)?, within + 32);
        if flags & HAS_INDEX != 0 {
            self.change(block, true, |content| {
                put_u32(content, within + 32, flags & !HAS_INDEX);
            })?;
        }
        Ok(())
    }

    /// Takes a free inode and writes it to the disk, without content. The caller
    /// has checked that the name is new.
    ///
    /// There is no clock yet, so the times of the inode stay 0.
    fn new_inode(&mut self, mode: u16, links: u16) -> Result<Inode, Error> {
        let inode = Inode {
            number: self.take(Pool::Inodes)? + 1,
            kind: mode & KIND_MASK,
            size: 0,
            sectors: 0,
            links,
            blocks: [0; BLOCK_NUMBERS],
        };
        let (block, within) = self.inode_place(inode.number)?;
        let inode_size = self.inode_size as usize;
        self.change(block, true, |content| {
            let raw = &mut content[within..within + inode_size];
            raw.fill(0);
            put_u16(raw, 0, mode);
            put_u16(raw, 26, links);
        })?;
        Ok(inode)
    }

    /// Creates an empty file in a directory.
    ///
    /// The order on the disk is: mark an inode as used, write the inode, add the name.
    /// If the machine stops in between, an inode can stay behind that has no name.
    pub fn create(&mut self, directory: &mut Inode, name: &[u8]) -> Result<Inode, Error> {
        self.prepare_change(directory, name)?;
        if self.lookup(directory, name)?.is_some() {
            return Err(Error::Exists);
        }
        let inode = self.new_inode(NEW_FILE, 1)?;
        self.add_entry(directory, name, inode.number, ENTRY_OF_FILE)?;
        Ok(inode)
    }

    /// Counts a directory more or less in the group of its inode.
    fn count_directory(&mut self, number: u32, more: bool) -> Result<(), Error> {
        let (table_block, entry) = self.group_entry((number - 1) / self.inodes_per_group);
        self.change(table_block, true, |table| {
            let count = u16_at(table, entry + DIRECTORIES_AT);
            let count = if more {
                count.saturating_add(1)
            } else {
                count.saturating_sub(1)
            };
            put_u16(table, entry + DIRECTORIES_AT, count);
        })
    }

    /// Creates an empty directory in a directory.
    ///
    /// A directory starts with two names: `.` for itself and `..` for the directory
    /// that contains it. Both count as names of those directories, like the name in
    /// the directory above.
    ///
    /// The order on the disk is the one of a new file, with the first block of the
    /// new directory before its inode.
    pub fn create_directory(&mut self, parent: &mut Inode, name: &[u8]) -> Result<Inode, Error> {
        self.prepare_change(parent, name)?;
        if self.lookup(parent, name)?.is_some() {
            return Err(Error::Exists);
        }
        if parent.links >= MOST_LINKS {
            return Err(Error::Unsupported("so many directories in one"));
        }
        let mut inode = self.new_inode(NEW_DIRECTORY, 2)?;
        self.count_directory(inode.number, true)?;

        let block = self.new_block(&mut inode, false)?;
        let kind = if self.entries_with_kinds {
            ENTRY_OF_DIRECTORY
        } else {
            0
        };
        let (itself, above) = (inode.number, parent.number);
        self.change(block, false, |content| {
            let first = entry_size(1);
            put_u32(content, 0, itself);
            put_u16(content, 4, first as u16);
            content[6..9].copy_from_slice(&[1, kind, b'.']);
            let second = &mut content[first..];
            put_u32(second, 0, above);
            put_u16(second, 4, second.len() as u16);
            second[6..10].copy_from_slice(&[2, kind, b'.', b'.']);
        })?;
        inode.blocks[0] = block;
        inode.size = self.block_size as u64;
        self.store_inode(&inode)?;

        self.add_entry(parent, name, inode.number, ENTRY_OF_DIRECTORY)?;
        parent.links += 1;
        self.store_inode(parent)?;
        Ok(inode)
    }

    /// Gives back the blocks that a block full of block numbers leads to, and the
    /// block itself. With `levels` above 0, the numbers stand for further such blocks.
    fn free_table(&mut self, table: u32, levels: u32) -> Result<(), Error> {
        if table == 0 {
            return Ok(());
        }
        for index in 0..self.block_size / 4 {
            match u32_at(self.block(table)?, index * 4) {
                0 => (),
                block if levels > 0 => self.free_table(block, levels - 1)?,
                block => self.free_block(block)?,
            }
        }
        self.free_block(table)
    }

    /// Clears an inode, and gives its blocks and the inode itself back.
    ///
    /// An inode that is free is all zeros, like one that was never used. Linux keeps
    /// the content and adds the time of the removal, for which there is no clock yet.
    fn release(&mut self, inode: &Inode) -> Result<(), Error> {
        let (block, within) = self.inode_place(inode.number)?;
        let inode_size = self.inode_size as usize;
        self.change(block, true, |content| {
            content[within..within + inode_size].fill(0);
        })?;
        for block in inode.blocks.into_iter().take(DIRECT_BLOCKS as usize) {
            if block != 0 {
                self.free_block(block)?;
            }
        }
        self.free_table(inode.blocks[12], 0)?;
        self.free_table(inode.blocks[13], 1)?;
        self.search_group[Pool::Inodes as usize] = (inode.number - 1) / self.inodes_per_group;
        self.mark(Pool::Inodes, inode.number - 1, false)
    }

    /// Removes a name of a file from a directory. With its last name, the file itself
    /// goes, and its blocks are free again.
    ///
    /// The order on the disk is: remove the name, clear the inode, mark the blocks and
    /// the inode as free. If the machine stops in between, an inode without a name or
    /// blocks without a file can stay behind, but nothing points to what is free.
    pub fn remove(&mut self, directory: &Inode, name: &[u8]) -> Result<(), Error> {
        self.prepare_change(directory, name)?;
        let number = self.lookup(directory, name)?.ok_or(Error::Missing)?;
        let mut inode = self.inode(number)?;
        if !inode.is_file() {
            return Err(Error::NotAFile);
        }
        if inode.blocks[14] != 0 {
            return Err(Error::Unsupported("a file this large"));
        }
        self.remove_entry(directory, name)?;
        if inode.links > 1 {
            inode.links -= 1;
            return self.store_inode(&inode);
        }
        self.release(&inode)
    }

    /// Removes an empty directory from a directory. The order on the disk is the one
    /// of a file.
    pub fn remove_directory(&mut self, parent: &mut Inode, name: &[u8]) -> Result<(), Error> {
        self.prepare_change(parent, name)?;
        let number = self.lookup(parent, name)?.ok_or(Error::Missing)?;
        let inode = self.inode(number)?;
        if !inode.is_directory() {
            return Err(Error::NotADirectory);
        }
        if inode.blocks[14] != 0 {
            return Err(Error::Unsupported("a directory this large"));
        }
        let mut position = 0;
        while let Some((entry, next)) = self.entry(&inode, position)? {
            if entry.name() != b"." && entry.name() != b".." {
                return Err(Error::NotEmpty);
            }
            position = next;
        }
        self.remove_entry(parent, name)?;
        // The directory above loses the name `..` that stood for it.
        parent.links = parent.links.saturating_sub(1);
        self.store_inode(parent)?;
        self.release(&inode)?;
        self.count_directory(number, false)
    }

    /// Whether a directory is another one, or inside of it at any depth.
    fn is_inside(&mut self, directory: &Inode, other: u32) -> Result<bool, Error> {
        let mut above = *directory;
        for _ in 0..DEEPEST {
            if above.number == other {
                return Ok(true);
            }
            if above.number == ROOT {
                return Ok(false);
            }
            let up = self.lookup(&above, b"..")?;
            above = self.inode(up.ok_or(Error::Damaged("a directory without the one above"))?)?;
        }
        Err(Error::Damaged("directories that contain each other"))
    }

    /// Gives a file or a directory another name, in the same directory or in another
    /// one. The two directories are given by the numbers of their inodes. The new
    /// name must not exist.
    ///
    /// The order on the disk is: add the new name, remove the old one, and for a
    /// directory that moves, change what it knows as the directory above it and
    /// count it there. If the machine stops in between, the file has two names, but
    /// it is never without one.
    pub fn rename(
        &mut self,
        from: u32,
        name: &[u8],
        to: u32,
        new_name: &[u8],
    ) -> Result<(), Error> {
        let mut source = self.inode(from)?;
        let mut target = self.inode(to)?;
        self.prepare_change(&source, name)?;
        self.prepare_change(&target, new_name)?;
        let number = self.lookup(&source, name)?.ok_or(Error::Missing)?;
        if self.lookup(&target, new_name)?.is_some() {
            return Err(Error::Exists);
        }
        let moved = self.inode(number)?;
        let kind = match (moved.is_directory(), moved.is_file()) {
            (true, _) => ENTRY_OF_DIRECTORY,
            (_, true) => ENTRY_OF_FILE,
            _ => return Err(Error::NotAFile),
        };
        let to_another_directory = moved.is_directory() && from != to;
        if to_another_directory {
            if target.links >= MOST_LINKS {
                return Err(Error::Unsupported("so many directories in one"));
            }
            if self.is_inside(&target, number)? {
                return Err(Error::IntoItself);
            }
        }

        self.add_entry(&mut target, new_name, number, kind)?;
        if from == to {
            // The new name can have made the directory larger.
            source = target;
        }
        self.remove_entry(&source, name)?;
        if to_another_directory {
            let block = self.directory_block(&moved, 0)?;
            let place = self.search_entries(block, |place, _, content| {
                let its_name = &content[place + ENTRY_HEADER..];
                (content[place + 6] == 2 && its_name.starts_with(b"..")).then_some(place)
            })?;
            let place = place.ok_or(Error::Damaged("a directory without the one above"))?;
            self.change(block, true, |content| put_u32(content, place, to))?;
            // The name `..` counts as a name of the directory above.
            target.links += 1;
            self.store_inode(&target)?;
            source.links = source.links.saturating_sub(1);
            self.store_inode(&source)?;
        }
        Ok(())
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
