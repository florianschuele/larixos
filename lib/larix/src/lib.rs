// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! The interface of the Larix kernel for programs in Rust.
//!
//! This library is the only place for `unsafe` code outside the kernel. Everything
//! that it offers can be used without breaking the rules of Rust, whatever a program
//! does with it.

#![cfg_attr(target_os = "none", no_std)]

mod arguments;
mod channel;
mod device;
mod error;
mod files;
mod handle;
mod heap;
mod interface;
mod memory;
mod message;
mod print;
mod process;
mod program;
pub mod protocol;
// Only on LarixOS itself. On a normal system, programs start in the usual way.
#[cfg(target_os = "none")]
mod start;
mod time;

pub use arguments::{Arguments, arguments, start_directory};
pub use channel::{Caller, Channel, Received, Waiting};
pub use device::{DeviceMemory, Interrupts, Ports, ProcessInfo, ScreenLayout};
pub use error::Error;
pub use files::{BootFile, BootFiles, boot_files};
pub use handle::{Handle, Rights};
#[cfg(target_os = "none")]
pub use heap::heap_size;
pub use memory::{Mapping, Memory, Register};
pub use message::Message;
pub use print::{print, print_bytes};
pub use process::{Access, End, Process};
pub use program::{LoadError, Program};
pub use time::{now, sleep};

/// Ends the program. The result goes to whoever waits for it.
pub fn exit(result: u8) -> ! {
    interface::exit(result)
}

/// Says which function is the main function of the program.
#[macro_export]
macro_rules! main {
    ($function:path) => {
        #[unsafe(no_mangle)]
        fn larix_main() {
            $function()
        }
    };
}
