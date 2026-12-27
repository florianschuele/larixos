// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! What Unix programs expect: files, standard input and output, and starting other
//! programs. This is the lower layer of the C library (D13), for programs in Rust.
//!
//! A program that uses this library finds six handles at fixed places when it starts:
//! its input, its output, its place for errors, the file service, the pipe service
//! and the supervisor. Whoever starts
//! the program decides what they lead to, so the program does not know whether it
//! writes to the console, into a file or into a pipe.

#![no_std]
#![forbid(unsafe_code)]

mod directory;
mod file;
mod lines;
mod print;
mod start;

use core::fmt;

use larix::LoadError;
use larix::protocol::CallError;

pub use directory::{LONGEST_PATH, change_directory, current_directory};
pub use file::{
    Directory, File, ProcessEntry, append, console_raw, create, create_directory, end_process,
    errors, input, list, open, output, pipe, process_after, remove, remove_directory, rename,
    shut_down, take_keys, watch_interrupt, window_service,
};
pub use lines::{LONGEST_LINE, Lines};
pub use print::{print, print_error};
pub use start::start;

/// Why something did not work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// The request did not reach the service, or its reply did not come back.
    Service(CallError),
    /// There is nothing with this name.
    NotFound,
    /// The path is longer than the system allows.
    LongPath,
    /// This is a directory, where a file was expected.
    IsDirectory,
    /// This is a file, where a directory was expected.
    NotDirectory,
    /// The service has refused the request. It does not say why.
    Refused,
    /// The file cannot run as a program.
    Program(LoadError),
}

/// Lets `?` turn an error of a request into this type.
impl From<CallError> for Error {
    fn from(error: CallError) -> Error {
        Error::Service(error)
    }
}

/// Lets `?` turn an error of the kernel into this type.
impl From<larix::Error> for Error {
    fn from(error: larix::Error) -> Error {
        Error::Service(CallError::Kernel(error))
    }
}

/// Lets `?` turn an error of loading a program into this type.
impl From<LoadError> for Error {
    fn from(error: LoadError) -> Error {
        Error::Program(error)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Error::Service(error) => error.fmt(f),
            Error::NotFound => f.write_str("there is nothing with this name"),
            Error::LongPath => f.write_str("the path is too long"),
            Error::IsDirectory => f.write_str("this is a directory"),
            Error::NotDirectory => f.write_str("this is not a directory"),
            Error::Refused => f.write_str("the service has refused the request"),
            Error::Program(error) => error.fmt(f),
        }
    }
}
