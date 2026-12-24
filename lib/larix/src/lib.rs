// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! The interface of the Larix kernel for programs in Rust.
//!
//! This library is the only place for `unsafe` code outside the kernel. Everything
//! that it offers can be used without breaking the rules of Rust, whatever a program
//! does with it.

#![cfg_attr(not(test), no_std)]

mod channel;
mod error;
mod files;
mod handle;
mod interface;
mod memory;
mod message;
mod print;
mod process;
mod program;
#[cfg(not(test))]
mod start;
mod time;

pub use channel::{Caller, Channel, Received};
pub use error::Error;
pub use files::{BootFile, BootFiles, boot_files};
pub use handle::{Handle, Rights};
pub use memory::{Mapping, Memory};
pub use message::Message;
pub use print::print;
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
