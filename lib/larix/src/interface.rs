// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! The system calls as the kernel defines them in `kernel/include/syscall.h`. A test at
//! the end of this file checks that both agree.

use core::arch::asm;

use crate::Error;

/// Numbers of the system calls. The unused ones are here to keep the list complete.
#[allow(dead_code, clippy::upper_case_acronyms)]
#[derive(Clone, Copy, Debug)]
#[repr(u64)]
pub enum SystemCall {
    Exit,
    Print,
    Sleep,
    Close,
    MemoryCreate,
    MemoryMap,
    MemoryUnmap,
    ProcessCreate,
    ProcessGive,
    ProcessStart,
    ProcessWait,
    ProcessEnd,
    ProcessWatch,
    ChannelCreate,
    Call,
    Receive,
    Reply,
    ReplyAndReceive,
    Notify,
    PortsPart,
    PortRead,
    PortWrite,
    InterruptPart,
    InterruptBind,
    InterruptAllow,
    InterruptMessage,
    DeviceMemory,
    DeviceBuffer,
    MemoryAddress,
    Time,
    LongestBlock,
    ProcessPriority,
    PowerOff,
    ProcessInfo,
    ProcessEndNumber,
    ScreenTake,
}

pub const HANDLE_SELF: u64 = 0;
pub const TIME_FOREVER: u64 = u64::MAX;
pub const RECEIVED_CALL: u64 = 0;
pub const LONGEST_PRINT: usize = 256;
pub const LARGEST_MESSAGE: usize = 1024;
pub const MOST_PASSED_HANDLES: usize = 4;

pub const MEMORY_READ: u64 = 0;
pub const MEMORY_WRITE: u64 = 1;
pub const MEMORY_EXECUTE: u64 = 2;

pub const LONGEST_NAME: usize = 31;
pub const PROCESS_CRASHED: u64 = 256;
pub const PROCESS_ENDED: u64 = 257;

/// The first program finds a list of the other files in the memory of this handle.
pub const HANDLE_FILE_LIST: u64 = 1;
/// The next two are for all ports and all interrupt lines of devices.
pub const HANDLE_ALL_PORTS: u64 = 2;
pub const HANDLE_ALL_INTERRUPTS: u64 = 3;
/// And one for all memory of devices.
pub const HANDLE_DEVICE_MEMORY: u64 = 4;
pub const MOST_FILES: usize = 16;

/// A handle inside a message.
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct PassedHandle {
    pub number: u64,
    pub rights: u64,
    pub label: u64,
}

/// `struct message` of the kernel.
#[derive(Debug)]
#[repr(C)]
pub struct RawMessage {
    pub label: u64,
    pub caller: u64,
    pub bits: u64,
    pub size: u64,
    pub handle_count: u64,
    pub handles: [PassedHandle; MOST_PASSED_HANDLES],
    pub data: [u8; LARGEST_MESSAGE],
}

// The kernel checks the same number.
const _: () = assert!(size_of::<RawMessage>() == 1160);

/// Runs a system call and turns negative results into errors.
///
/// # Safety
///
/// The kernel reads and writes memory of the program at the addresses among the
/// arguments. They must be valid for what the call does with them.
unsafe fn system_call(call: SystemCall, arguments: [u64; 4]) -> Result<u64, Error> {
    let result: i64;
    // SAFETY: The kernel changes only the registers listed here, and the caller of this
    // function guarantees the rest.
    unsafe {
        asm!(
            "syscall",
            inlateout("rax") call as u64 => result,
            in("rdi") arguments[0],
            in("rsi") arguments[1],
            in("rdx") arguments[2],
            in("r10") arguments[3],
            lateout("rcx") _,
            lateout("r11") _,
            options(nostack),
        );
    }
    u64::try_from(result).map_err(|_| Error::from_number(result))
}

pub fn exit(result: u8) -> ! {
    // SAFETY: No addresses.
    let _ = unsafe { system_call(SystemCall::Exit, [result.into(), 0, 0, 0]) };
    unreachable!("the kernel does not return from this call");
}

pub fn print(text: &[u8]) -> Result<(), Error> {
    let address = text.as_ptr() as u64;
    // SAFETY: The kernel only reads the text.
    unsafe { system_call(SystemCall::Print, [address, text.len() as u64, 0, 0]) }.map(drop)
}

pub fn sleep(nanoseconds: u64) {
    // SAFETY: No addresses.
    let _ = unsafe { system_call(SystemCall::Sleep, [nanoseconds, 0, 0, 0]) };
}

pub fn time() -> u64 {
    // SAFETY: No addresses. The call cannot fail.
    unsafe { system_call(SystemCall::Time, [0; 4]) }.unwrap_or(0)
}

pub fn close(handle: u64) {
    // SAFETY: No addresses.
    let _ = unsafe { system_call(SystemCall::Close, [handle, 0, 0, 0]) };
}

pub fn give_to_self(handle: u64, rights: u64) -> Result<u64, Error> {
    // SAFETY: No addresses.
    unsafe { system_call(SystemCall::ProcessGive, [HANDLE_SELF, handle, rights, 0]) }
}

pub fn give_to_self_labelled(handle: u64, rights: u64, label: u64) -> Result<u64, Error> {
    // SAFETY: No addresses.
    unsafe {
        system_call(
            SystemCall::ProcessGive,
            [HANDLE_SELF, handle, rights, label],
        )
    }
}

pub fn create_memory(size: u64) -> Result<u64, Error> {
    // SAFETY: No addresses.
    unsafe { system_call(SystemCall::MemoryCreate, [size, 0, 0, 0]) }
}

/// Maps memory in this process.
///
/// # Safety
///
/// Nothing in the program may rely on what is at this address.
pub unsafe fn map(memory: u64, address: u64, access: u64) -> Result<(), Error> {
    // SAFETY: The caller guarantees it.
    unsafe {
        system_call(
            SystemCall::MemoryMap,
            [HANDLE_SELF, memory, address, access],
        )
    }
    .map(drop)
}

/// Removes a mapping in this process.
///
/// # Safety
///
/// Nothing may use the memory at this address any more.
pub unsafe fn unmap(address: u64) {
    // SAFETY: The caller guarantees it.
    let _ = unsafe { system_call(SystemCall::MemoryUnmap, [HANDLE_SELF, address, 0, 0]) };
}

pub fn create_process(name: &[u8]) -> Result<u64, Error> {
    let address = name.as_ptr() as u64;
    // SAFETY: The kernel only reads the name.
    unsafe {
        system_call(
            SystemCall::ProcessCreate,
            [address, name.len() as u64, 0, 0],
        )
    }
}

/// Maps memory in another process. That cannot break anything in this one.
pub fn map_into(process: u64, memory: u64, address: u64, access: u64) -> Result<(), Error> {
    if process == HANDLE_SELF {
        return Err(Error::BadHandle);
    }
    // SAFETY: No addresses of this process.
    unsafe { system_call(SystemCall::MemoryMap, [process, memory, address, access]) }.map(drop)
}

/// Copies a handle into the table of another process and returns its number there.
pub fn give(process: u64, handle: u64, rights: u64, label: u64) -> Result<u64, Error> {
    // SAFETY: No addresses.
    unsafe { system_call(SystemCall::ProcessGive, [process, handle, rights, label]) }
}

pub fn start(process: u64, address: u64, stack: u64, argument: u64) -> Result<(), Error> {
    // SAFETY: The addresses are those of the other process.
    unsafe {
        system_call(
            SystemCall::ProcessStart,
            [process, address, stack, argument],
        )
    }
    .map(drop)
}

pub fn wait(process: u64) -> Result<u64, Error> {
    // SAFETY: No addresses.
    unsafe { system_call(SystemCall::ProcessWait, [process, 0, 0, 0]) }
}

pub fn set_priority(process: u64, priority: u64) -> Result<(), Error> {
    // SAFETY: No addresses.
    unsafe { system_call(SystemCall::ProcessPriority, [process, priority, 0, 0]) }.map(drop)
}

pub fn end(process: u64) -> Result<(), Error> {
    // SAFETY: No addresses.
    unsafe { system_call(SystemCall::ProcessEnd, [process, 0, 0, 0]) }.map(drop)
}

pub fn watch(process: u64, channel: u64, bits: u64) -> Result<(), Error> {
    // SAFETY: No addresses.
    unsafe { system_call(SystemCall::ProcessWatch, [process, channel, bits, 0]) }.map(drop)
}

pub fn create_channel() -> Result<u64, Error> {
    // SAFETY: No addresses.
    unsafe { system_call(SystemCall::ChannelCreate, [0; 4]) }
}

pub fn call(channel: u64, message: &mut RawMessage, time_limit: u64) -> Result<(), Error> {
    let address = message as *mut RawMessage as u64;
    // SAFETY: Nothing else can use the message until this function returns. Every value
    // that the kernel can write into it is valid.
    unsafe { system_call(SystemCall::Call, [channel, address, time_limit, 0]) }.map(drop)
}

pub fn receive(channel: u64, message: &mut RawMessage, time_limit: u64) -> Result<u64, Error> {
    let address = message as *mut RawMessage as u64;
    // SAFETY: As for call().
    unsafe { system_call(SystemCall::Receive, [channel, address, time_limit, 0]) }
}

pub fn reply(channel: u64, caller: u64, message: &RawMessage) -> Result<(), Error> {
    let address = message as *const RawMessage as u64;
    // SAFETY: The kernel only reads the message.
    unsafe { system_call(SystemCall::Reply, [channel, caller, address, 0]) }.map(drop)
}

pub fn reply_and_receive(
    channel: u64,
    caller: u64,
    message: &mut RawMessage,
) -> Result<u64, Error> {
    let address = message as *mut RawMessage as u64;
    // SAFETY: As for call(). The kernel has read the reply before it writes the next
    // message to the same place.
    unsafe {
        system_call(
            SystemCall::ReplyAndReceive,
            [channel, caller, address, address],
        )
    }
}

pub fn ports_part(ports: u64, first: u64, count: u64) -> Result<u64, Error> {
    // SAFETY: No addresses.
    unsafe { system_call(SystemCall::PortsPart, [ports, first, count, 0]) }
}

pub fn port_read(ports: u64, port: u64, size: u64) -> Result<u64, Error> {
    // SAFETY: No addresses. The kernel allows only ports of devices that the program
    // was given, and those are not part of its own memory.
    unsafe { system_call(SystemCall::PortRead, [ports, port, size, 0]) }
}

pub fn port_write(ports: u64, port: u64, size: u64, value: u64) -> Result<(), Error> {
    // SAFETY: As for port_read().
    unsafe { system_call(SystemCall::PortWrite, [ports, port, size, value]) }.map(drop)
}

pub fn power_off(ports: u64) -> Result<(), Error> {
    // SAFETY: No addresses.
    unsafe { system_call(SystemCall::PowerOff, [ports, 0, 0, 0]) }.map(drop)
}

/// What the kernel tells about a process, as `struct process_info` in syscall.h.
#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub struct RawProcessInfo {
    pub number: u64,
    pub priority: u64,
    pub memory: u64,
    pub time: u64,
    pub name: [u8; 32],
}

/// Returns whether there is a running process with a higher number than this one.
pub fn process_info(ports: u64, after: u64, info: &mut RawProcessInfo) -> Result<bool, Error> {
    let address = core::ptr::from_mut(info) as u64;
    // SAFETY: The address leads to a value of the size that the kernel writes, and
    // every content of it is valid.
    unsafe { system_call(SystemCall::ProcessInfo, [ports, after, address, 0]) }
        .map(|found| found != 0)
}

pub fn process_end_number(ports: u64, number: u64) -> Result<(), Error> {
    // SAFETY: No addresses.
    unsafe { system_call(SystemCall::ProcessEndNumber, [ports, number, 0, 0]) }.map(drop)
}

/// What the kernel tells about the screen, as `struct screen_info` in syscall.h.
#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub struct RawScreenInfo {
    pub width: u64,
    pub height: u64,
    pub stride: u64,
    pub red_shift: u64,
    pub green_shift: u64,
    pub blue_shift: u64,
}

/// Returns a handle for the memory of the screen.
pub fn screen_take(all: u64, info: &mut RawScreenInfo) -> Result<u64, Error> {
    let address = core::ptr::from_mut(info) as u64;
    // SAFETY: The address leads to a value of the size that the kernel writes, and
    // every content of it is valid.
    unsafe { system_call(SystemCall::ScreenTake, [all, address, 0, 0]) }
}

pub fn interrupt_part(interrupts: u64, line: u64) -> Result<u64, Error> {
    // SAFETY: No addresses.
    unsafe { system_call(SystemCall::InterruptPart, [interrupts, line, 0, 0]) }
}

pub fn interrupt_bind(interrupts: u64, channel: u64, bits: u64) -> Result<(), Error> {
    // SAFETY: No addresses.
    unsafe { system_call(SystemCall::InterruptBind, [interrupts, channel, bits, 0]) }.map(drop)
}

pub fn interrupt_allow(interrupts: u64) -> Result<(), Error> {
    // SAFETY: No addresses.
    unsafe { system_call(SystemCall::InterruptAllow, [interrupts, 0, 0, 0]) }.map(drop)
}

pub fn interrupt_message(interrupts: u64) -> Result<u64, Error> {
    // SAFETY: No addresses.
    unsafe { system_call(SystemCall::InterruptMessage, [interrupts, 0, 0, 0]) }
}

pub fn device_memory(all: u64, physical: u64, size: u64) -> Result<u64, Error> {
    // SAFETY: No addresses of this process.
    unsafe { system_call(SystemCall::DeviceMemory, [all, physical, size, 0]) }
}

pub fn device_buffer(all: u64, size: u64) -> Result<u64, Error> {
    // SAFETY: No addresses.
    unsafe { system_call(SystemCall::DeviceBuffer, [all, size, 0, 0]) }
}

pub fn memory_address(memory: u64) -> Result<u64, Error> {
    // SAFETY: No addresses of this process.
    unsafe { system_call(SystemCall::MemoryAddress, [memory, 0, 0, 0]) }
}

pub fn notify(channel: u64, bits: u64) -> Result<(), Error> {
    // SAFETY: No addresses.
    unsafe { system_call(SystemCall::Notify, [channel, bits, 0, 0]) }.map(drop)
}

/// Compares this file with the header of the kernel.
#[cfg(test)]
mod tests {
    use super::*;
    use std::{format, fs, string::String, vec::Vec};

    fn header() -> String {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../kernel/include/syscall.h"
        );
        let text = fs::read_to_string(path).expect("the header of the kernel is missing");
        // Without comments.
        text.lines()
            .map(|line| line.split("//").next().unwrap_or(""))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// "SYSCALL_MEMORY_MAP" becomes "MemoryMap".
    fn rust_name(c_name: &str) -> String {
        c_name
            .split('_')
            .skip(1)
            .map(|word| format!("{}{}", &word[..1], word[1..].to_lowercase()))
            .collect()
    }

    #[test]
    fn numbers_of_system_calls() {
        let text = header();
        let names: Vec<String> = text
            .split([',', '{', '}'])
            .map(str::trim)
            .filter(|word| word.starts_with("SYSCALL_") && !word.contains(' '))
            .map(rust_name)
            .collect();
        assert_eq!(names.len(), SystemCall::ScreenTake as usize + 1);
        for (number, name) in names.iter().enumerate() {
            // SAFETY: The line above has checked that this number exists.
            let call: SystemCall = unsafe { core::mem::transmute(number as u64) };
            assert_eq!(format!("{call:?}"), *name);
        }
    }

    fn assert_value(name: &str, value: i64) {
        let text = header();
        let found = text.split([',', '{', '}']).map(str::trim).find_map(|word| {
            let (left, right) = word.split_once('=')?;
            (left.trim() == name).then(|| right.trim().parse::<i64>().ok())?
        });
        assert_eq!(found, Some(value), "{name}");
    }

    #[test]
    fn limits() {
        assert_value("HANDLE_SELF", HANDLE_SELF as i64);
        assert_value("RECEIVED_CALL", RECEIVED_CALL as i64);
        assert_value("LONGEST_PRINT", LONGEST_PRINT as i64);
        assert_value("LARGEST_MESSAGE", LARGEST_MESSAGE as i64);
        assert_value("MOST_PASSED_HANDLES", MOST_PASSED_HANDLES as i64);
        assert_value("LONGEST_NAME", LONGEST_NAME as i64);
        assert_value("PROCESS_CRASHED", PROCESS_CRASHED as i64);
        assert_value("PROCESS_ENDED", PROCESS_ENDED as i64);
        assert_value("HANDLE_FILE_LIST", HANDLE_FILE_LIST as i64);
        assert_value("HANDLE_ALL_PORTS", HANDLE_ALL_PORTS as i64);
        assert_value("HANDLE_ALL_INTERRUPTS", HANDLE_ALL_INTERRUPTS as i64);
        assert_value("HANDLE_DEVICE_MEMORY", HANDLE_DEVICE_MEMORY as i64);
        assert_value("MOST_FILES", MOST_FILES as i64);
    }

    #[test]
    fn errors() {
        for number in -11..0 {
            let error = Error::from_number(number);
            let name = format!("{error:?}")
                .chars()
                .fold(String::from("ERROR"), |name, c| {
                    let separator = if c.is_uppercase() { "_" } else { "" };
                    format!("{name}{separator}{}", c.to_uppercase())
                });
            assert_value(&name, number);
        }
    }
}
