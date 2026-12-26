// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! What the library remembers for the program: which number stands for which open
//! file, and which one for which program that it has started.

use core::cell::UnsafeCell;

use larix::Process;
use unix::File;

/// How many files a program can have open at once, with the three from its start.
pub const MOST_FILES: usize = 16;
/// How many programs it can have started and not yet waited for.
pub const MOST_CHILDREN: usize = 8;

pub struct State {
    /// The index is the number that C programs use for the file.
    pub files: [Option<File>; MOST_FILES],
    /// The number of a child for C programs is its index plus 1.
    pub children: [Option<Process>; MOST_CHILDREN],
    /// Whether the three files from the start have their numbers already.
    started: bool,
}

struct Shared(UnsafeCell<State>);

// SAFETY: A program has one thread, so nothing uses the state at the same time.
unsafe impl Sync for Shared {}

static STATE: Shared = Shared(UnsafeCell::new(State {
    files: [const { None }; MOST_FILES],
    children: [const { None }; MOST_CHILDREN],
    started: false,
}));

/// Lets a function use the state. The function must not call this again.
pub fn with<T>(action: impl FnOnce(&mut State) -> T) -> T {
    // SAFETY: A program has one thread, and no function that gets the state calls
    // this one again, so this is the only reference.
    let state = unsafe { &mut *STATE.0.get() };
    if !state.started {
        state.started = true;
        state.files[0] = Some(unix::input());
        state.files[1] = Some(unix::output());
        state.files[2] = Some(unix::errors());
    }
    action(state)
}
