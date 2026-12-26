// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Turns a file in the ELF format into a process that is ready to start. The file can
//! contain anything: a wrong one only leads to an error.

use core::fmt;

use crate::arguments::{ARGUMENTS_ADDRESS, ARGUMENTS_SIZE};
use crate::{Access, Error, Mapping, Memory, Process};

const PAGE_SIZE: u64 = 4096;

/// Every program gets a stack of this size, which ends at this address.
const STACK_SIZE: u64 = 64 * 1024;
const STACK_END: u64 = 0x7fff_ff00_0000;

// The ELF format, as far as this code needs it.
const HEADER_SIZE: usize = 64;
const SEGMENT_SIZE: usize = 56;
const MARK: [u8; 4] = *b"\x7fELF";
const BITS_64: u8 = 2;
const LITTLE_ENDIAN: u8 = 1;
const TYPE_PROGRAM: u16 = 2; // With fixed addresses.
const CPU_X86_64: u16 = 62;
const SEGMENT_LOAD: u32 = 1;
const SEGMENT_INTERPRETER: u32 = 3; // Needs a second program that loads libraries.
const FLAG_EXECUTE: u32 = 1 << 0;
const FLAG_WRITE: u32 = 1 << 1;

/// Why a file cannot run as a program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadError {
    /// It is not in the ELF format, or made for another kind of system.
    NotAProgram,
    /// The file ends before the data that it promises.
    Incomplete,
    /// A part of it has an impossible address or size.
    BadLayout,
    /// A part of it is both writable and executable.
    WritableCode,
    /// It needs shared libraries, which do not exist yet.
    NeedsLibraries,
    /// Its directory and its arguments do not fit into their page, or one of them
    /// contains a zero byte.
    BadArguments,
    /// The kernel has refused a step.
    Kernel(Error),
}

/// Lets `?` turn an error of the kernel into this type.
impl From<Error> for LoadError {
    fn from(error: Error) -> LoadError {
        LoadError::Kernel(error)
    }
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            LoadError::NotAProgram => "this is not a program for this system",
            LoadError::Incomplete => "the file is incomplete",
            LoadError::BadLayout => "it has an impossible address or size",
            LoadError::WritableCode => "it has memory that is both writable and executable",
            LoadError::NeedsLibraries => "it needs shared libraries, which do not exist yet",
            LoadError::BadArguments => "its arguments are too long or contain a zero byte",
            LoadError::Kernel(error) => return error.fmt(f),
        })
    }
}

/// The bytes of a number at a position in a header.
fn field<const N: usize>(bytes: &[u8], offset: usize) -> [u8; N] {
    let mut field = [0; N];
    field.copy_from_slice(&bytes[offset..offset + N]);
    field
}

/// What the start of the file says about the rest.
#[derive(Debug, PartialEq, Eq)]
struct Header {
    start: u64,
    /// Where the list of segments is in the file.
    segments: usize,
    segment_count: usize,
}

impl Header {
    fn parse(bytes: &[u8; HEADER_SIZE], file_size: usize) -> Result<Header, LoadError> {
        let is_program = bytes[..4] == MARK
            && bytes[4] == BITS_64
            && bytes[5] == LITTLE_ENDIAN
            && u16::from_le_bytes(field(bytes, 16)) == TYPE_PROGRAM
            && u16::from_le_bytes(field(bytes, 18)) == CPU_X86_64;
        if !is_program {
            return Err(LoadError::NotAProgram);
        }
        let segments = u64::from_le_bytes(field(bytes, 32));
        let segment_size = u16::from_le_bytes(field(bytes, 54)) as usize;
        let segment_count = u16::from_le_bytes(field(bytes, 56)) as usize;
        let segments = usize::try_from(segments)
            .ok()
            .filter(|&segments| segments <= file_size)
            .ok_or(LoadError::Incomplete)?;
        if segment_size != SEGMENT_SIZE || segment_count > (file_size - segments) / SEGMENT_SIZE {
            return Err(LoadError::Incomplete);
        }
        Ok(Header {
            start: u64::from_le_bytes(field(bytes, 24)),
            segments,
            segment_count,
        })
    }
}

/// A part of the program that has the same access rights everywhere, after all checks.
#[derive(Debug, PartialEq, Eq)]
struct Segment {
    /// Where its data is in the file, and how much. The rest of its memory stays 0.
    file_offset: usize,
    file_size: usize,
    /// The memory for it, in whole pages.
    address: u64,
    size: usize,
    /// How far behind the start of the memory the data begins.
    skip: usize,
    access: Access,
}

impl Segment {
    /// Returns `None` for an entry that needs no memory.
    fn parse(bytes: &[u8; SEGMENT_SIZE], whole_file: usize) -> Result<Option<Segment>, LoadError> {
        let kind = u32::from_le_bytes(field(bytes, 0));
        let flags = u32::from_le_bytes(field(bytes, 4));
        let file_offset = u64::from_le_bytes(field(bytes, 8));
        let address = u64::from_le_bytes(field(bytes, 16));
        let file_size = u64::from_le_bytes(field(bytes, 32));
        let memory_size = u64::from_le_bytes(field(bytes, 40));

        if kind == SEGMENT_INTERPRETER {
            return Err(LoadError::NeedsLibraries);
        }
        if kind != SEGMENT_LOAD || memory_size == 0 {
            return Ok(None);
        }
        let whole_file = whole_file as u64;
        if file_offset > whole_file || file_size > whole_file - file_offset {
            return Err(LoadError::Incomplete);
        }
        // A wrong file can ask for anything, so every step is checked for overflow.
        let start = address / PAGE_SIZE * PAGE_SIZE;
        let end = address
            .checked_add(memory_size)
            .and_then(|end| end.checked_next_multiple_of(PAGE_SIZE))
            .ok_or(LoadError::BadLayout)?;
        if file_size > memory_size {
            return Err(LoadError::BadLayout);
        }
        let access = match (flags & FLAG_WRITE != 0, flags & FLAG_EXECUTE != 0) {
            (true, true) => return Err(LoadError::WritableCode),
            (true, false) => Access::Write,
            (false, true) => Access::Execute,
            (false, false) => Access::Read,
        };
        Ok(Some(Segment {
            file_offset: file_offset as usize,
            file_size: file_size as usize,
            address: start,
            size: usize::try_from(end - start).map_err(|_| LoadError::BadLayout)?,
            skip: (address - start) as usize,
            access,
        }))
    }

    /// Creates the memory, fills it from the file and maps it in the process.
    fn load(&self, process: &Process, file: &Mapping) -> Result<(), Error> {
        let memory = Memory::create(self.size)?;
        // The mapping in this program ends with the inner block.
        {
            let mut content = memory.map_writable(self.size)?;
            content.copy_from(self.skip, file, self.file_offset, self.file_size);
        }
        process.map(&memory, self.address, self.access)
    }
}

/// A process with a program in its memory, which has not started yet. Until then, it
/// can still be given handles.
#[derive(Debug)]
pub struct Program {
    process: Process,
    start: u64,
    /// How many bytes its directory and its arguments have, with the zero byte behind
    /// each of them.
    arguments: usize,
}

impl Program {
    /// Creates a process and loads a file into it. The size is the one of the file,
    /// which can be smaller than its memory.
    pub fn load(name: &str, file: &Memory, size: usize) -> Result<Program, LoadError> {
        if size < HEADER_SIZE {
            return Err(LoadError::NotAProgram);
        }
        let file = file.map(size)?;
        let mut bytes = [0; HEADER_SIZE];
        file.read_bytes(0, &mut bytes);
        let header = Header::parse(&bytes, size)?;

        let process = Process::create(name)?;
        for i in 0..header.segment_count {
            let mut bytes = [0; SEGMENT_SIZE];
            file.read_bytes(header.segments + i * SEGMENT_SIZE, &mut bytes);
            if let Some(segment) = Segment::parse(&bytes, size)? {
                segment.load(&process, &file)?;
            }
        }
        let stack = Memory::create(STACK_SIZE as usize)?;
        process.map(&stack, STACK_END - STACK_SIZE, Access::Write)?;
        Ok(Program {
            process,
            start: header.start,
            arguments: 0,
        })
    }

    /// Gives the program the directory in which it starts and its arguments. It
    /// finds them with [`start_directory`](crate::start_directory) and
    /// [`arguments`](crate::arguments). They go into one page of its memory, each one
    /// with a zero byte behind it. Possible only once.
    pub fn set_arguments(&mut self, directory: &str, arguments: &[&str]) -> Result<(), LoadError> {
        let texts = || core::iter::once(&directory).chain(arguments);
        let length: usize = texts().map(|text| text.len() + 1).sum();
        let with_zero = texts().any(|text| text.contains('\0'));
        if length > ARGUMENTS_SIZE || with_zero {
            return Err(LoadError::BadArguments);
        }
        let memory = Memory::create(ARGUMENTS_SIZE)?;
        // The mapping in this program ends with the inner block. After that, nobody
        // can change the arguments any more.
        {
            let mut page = memory.map_writable(ARGUMENTS_SIZE)?;
            let mut offset = 0;
            for text in texts() {
                page.write_bytes(offset, text.as_bytes());
                offset += text.len() + 1;
            }
        }
        self.process.map(&memory, ARGUMENTS_ADDRESS, Access::Read)?;
        self.arguments = length;
        Ok(())
    }

    /// The process, for example to give it handles.
    pub fn process(&self) -> &Process {
        &self.process
    }

    /// Lets the program run. This uses the value up, so a program cannot start twice.
    pub fn start(self) -> Result<Process, Error> {
        self.process
            .start(self.start, STACK_END, self.arguments as u64)?;
        Ok(self.process)
    }
}

/// Files that are wrong in different ways. Loading itself is tested on the real system.
#[cfg(test)]
mod tests {
    use super::*;

    fn header() -> [u8; HEADER_SIZE] {
        let mut bytes = [0; HEADER_SIZE];
        bytes[..4].copy_from_slice(&MARK);
        bytes[4] = BITS_64;
        bytes[5] = LITTLE_ENDIAN;
        bytes[16..18].copy_from_slice(&TYPE_PROGRAM.to_le_bytes());
        bytes[18..20].copy_from_slice(&CPU_X86_64.to_le_bytes());
        bytes[24..32].copy_from_slice(&0x40_1000_u64.to_le_bytes());
        bytes[32..40].copy_from_slice(&64_u64.to_le_bytes());
        bytes[54..56].copy_from_slice(&(SEGMENT_SIZE as u16).to_le_bytes());
        bytes[56..58].copy_from_slice(&2_u16.to_le_bytes());
        bytes
    }

    fn segment(
        flags: u32,
        offset: u64,
        address: u64,
        file: u64,
        memory: u64,
    ) -> [u8; SEGMENT_SIZE] {
        let mut bytes = [0; SEGMENT_SIZE];
        bytes[..4].copy_from_slice(&SEGMENT_LOAD.to_le_bytes());
        bytes[4..8].copy_from_slice(&flags.to_le_bytes());
        bytes[8..16].copy_from_slice(&offset.to_le_bytes());
        bytes[16..24].copy_from_slice(&address.to_le_bytes());
        bytes[32..40].copy_from_slice(&file.to_le_bytes());
        bytes[40..48].copy_from_slice(&memory.to_le_bytes());
        bytes
    }

    #[test]
    fn good_header() {
        let expected = Header {
            start: 0x40_1000,
            segments: 64,
            segment_count: 2,
        };
        assert_eq!(
            Header::parse(&header(), 64 + 2 * SEGMENT_SIZE),
            Ok(expected)
        );
    }

    #[test]
    fn wrong_headers() {
        assert_eq!(
            Header::parse(&[0; HEADER_SIZE], 1000),
            Err(LoadError::NotAProgram)
        );
        let mut other_cpu = header();
        other_cpu[18] = 183;
        assert_eq!(Header::parse(&other_cpu, 1000), Err(LoadError::NotAProgram));
        // One byte is missing for the second segment.
        assert_eq!(
            Header::parse(&header(), 64 + 2 * SEGMENT_SIZE - 1),
            Err(LoadError::Incomplete)
        );
        let mut far_away = header();
        far_away[32..40].copy_from_slice(&u64::MAX.to_le_bytes());
        assert_eq!(Header::parse(&far_away, 1000), Err(LoadError::Incomplete));
        let mut other_size = header();
        other_size[54] = 32;
        assert_eq!(Header::parse(&other_size, 1000), Err(LoadError::Incomplete));
    }

    #[test]
    fn good_segment() {
        let bytes = segment(FLAG_EXECUTE, 0x200, 0x40_1234, 0x100, 0x2000);
        let expected = Segment {
            file_offset: 0x200,
            file_size: 0x100,
            address: 0x40_1000,
            size: 0x3000,
            skip: 0x234,
            access: Access::Execute,
        };
        assert_eq!(Segment::parse(&bytes, 0x300), Ok(Some(expected)));
    }

    #[test]
    fn segments_without_memory() {
        let mut note = segment(0, 0, 0, 0, 100);
        note[0] = 4;
        assert_eq!(Segment::parse(&note, 1000), Ok(None));
        assert_eq!(Segment::parse(&segment(0, 0, 0x1000, 0, 0), 1000), Ok(None));
    }

    #[test]
    fn wrong_segments() {
        let parse = |bytes| Segment::parse(&bytes, 0x1000);
        let both = FLAG_WRITE | FLAG_EXECUTE;
        assert_eq!(
            parse(segment(both, 0, 0x1000, 0, 1)),
            Err(LoadError::WritableCode)
        );
        assert_eq!(
            parse(segment(0, 0x1001, 0x1000, 0, 1)),
            Err(LoadError::Incomplete)
        );
        assert_eq!(
            parse(segment(0, 0x800, 0x1000, 0x801, 0x1000)),
            Err(LoadError::Incomplete)
        );
        assert_eq!(
            parse(segment(0, u64::MAX, 0x1000, 2, 2)),
            Err(LoadError::Incomplete)
        );
        assert_eq!(
            parse(segment(0, 0, 0x1000, 2, 1)),
            Err(LoadError::BadLayout)
        );
        assert_eq!(
            parse(segment(0, 0, u64::MAX, 0, 1)),
            Err(LoadError::BadLayout)
        );
        assert_eq!(
            parse(segment(0, 0, 0x1000, 0, u64::MAX)),
            Err(LoadError::BadLayout)
        );
        // The end of the last page would be behind the largest number.
        assert_eq!(
            parse(segment(0, 0, u64::MAX - 10, 0, 5)),
            Err(LoadError::BadLayout)
        );
        let mut library = segment(0, 0, 0, 0, 0);
        library[0] = SEGMENT_INTERPRETER as u8;
        assert_eq!(parse(library), Err(LoadError::NeedsLibraries));
    }
}
