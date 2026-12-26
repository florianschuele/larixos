// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! What happens before the main function of a program, and after an error.

use core::arch::naked_asm;
use core::panic::PanicInfo;

use crate::{exit, println};

/// The first code of every program. The stack pointer is a multiple of 16 here, as a
/// function expects it for its caller. The first register for arguments holds what the
/// starter of the program has handed to the kernel, and the call leaves it there.
///
/// # Safety
///
/// Only the kernel may jump here.
#[unsafe(no_mangle)]
#[unsafe(naked)]
unsafe extern "C" fn _start() -> ! {
    naked_asm!("call {start}", "ud2", start = sym start);
}

extern "C" fn start(arguments_length: u64) -> ! {
    crate::arguments::set_length(arguments_length);
    // SAFETY: The macro larix::main! defines this function with the same type.
    unsafe extern "Rust" {
        safe fn larix_main();
    }
    larix_main();
    exit(0)
}

/// Rust calls this when a program makes a mistake that it notices itself, for example
/// when it uses an element behind the end of an array.
#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    println!("a program stopped: {info}");
    exit(101)
}
