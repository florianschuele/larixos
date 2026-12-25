// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Reads descriptions of interfaces and generates the code for their messages. It runs
//! on the computer that builds LarixOS, not on LarixOS itself.
//!
//! A description is a text file like this one:
//!
//! ```text
//! interface keyboard 0.1
//!
//! # Returns the next key.
//! request 1 next_key repeatable waits
//!     reply
//!         character: u32
//! ```
//!
//! Each line starts with a word that says what it is. Indentation only helps the
//! reader. A request has a number, which never changes, and fields with a name and a
//! type. The fields after `reply` come back to the caller. `repeatable` marks a request
//! that may be sent again when the service has restarted in the middle of it. `waits`
//! marks a request that the service can answer later, while the caller waits.

mod generate;
mod parse;

pub use generate::generate;
pub use parse::{Error, parse};

/// A set of requests that a service answers.
#[derive(Debug, PartialEq, Eq)]
pub struct Interface {
    /// The name, in small letters.
    pub name: String,
    /// A new major version can change anything.
    pub major: u16,
    /// A new minor version only adds requests.
    pub minor: u16,
    /// In the order of the description.
    pub requests: Vec<Request>,
}

/// A message to a service, and its reply.
#[derive(Debug, PartialEq, Eq)]
pub struct Request {
    /// Identifies the request in a message. 0 is taken, see [`VERSION_REQUEST`].
    pub number: u32,
    /// The name, in small letters.
    pub name: String,
    /// Whether it may be sent again after the service has restarted.
    pub repeatable: bool,
    /// Whether the service can answer it later, when it has what the caller wants.
    pub waits: bool,
    /// The comment lines in front of it.
    pub comment: Vec<String>,
    /// What the caller sends.
    pub fields: Vec<Field>,
    /// What comes back.
    pub reply: Vec<Field>,
}

/// A value in a message.
#[derive(Debug, PartialEq, Eq)]
pub struct Field {
    /// The name, in small letters.
    pub name: String,
    /// What kind of value it is.
    pub kind: Kind,
}

/// The kinds of values. All of them have a fixed size, so every field has a fixed
/// position in its message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A number without a sign, with this many bytes.
    Unsigned(usize),
    /// A number with a sign, with this many bytes.
    Signed(usize),
    /// True or false, in one byte.
    Bool,
    /// This many bytes, whatever they mean.
    Bytes(usize),
    /// A text of up to this many bytes. It always takes the room of the longest one,
    /// and two bytes for its length.
    Text(usize),
    /// A handle that the receiver gets with these rights, as the kernel numbers
    /// them, or none. It takes one byte in the message, which says whether it is there.
    Handle(u64),
}

impl Kind {
    /// How many bytes a value takes in a message.
    pub fn size(self) -> usize {
        match self {
            Kind::Unsigned(size) | Kind::Signed(size) | Kind::Bytes(size) => size,
            Kind::Bool | Kind::Handle(_) => 1,
            Kind::Text(size) => size + 2,
        }
    }
}

/// Every service answers this request by itself, with its major and minor version.
pub const VERSION_REQUEST: u32 = 0;

/// A message starts with the number of the request, or with the result of the service.
pub const HEADER_SIZE: usize = 4;

/// The kernel carries no more data than this in one message.
pub const LARGEST_MESSAGE: usize = 1024;
