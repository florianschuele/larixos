// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! What the generated code for interfaces has in common. Programs normally do not use
//! this directly, apart from [`CallError`].
//!
//! A request starts with its number, and a reply with the result of the service. The
//! fields follow in the order of the description, without gaps. Numbers have their
//! lowest byte first.

use core::fmt;
use core::time::Duration;

use crate::interface::LARGEST_MESSAGE;
use crate::{Channel, Error, Message};

/// The service has answered the request.
pub const OK: u32 = 0;
/// The service does not know a request with this number.
pub const UNKNOWN_REQUEST: u32 = 1;
/// The request was too short or too long.
pub const BAD_MESSAGE: u32 = 2;

/// Too many callers already wait for an answer of the service.
pub const BUSY: u32 = 3;

/// How many callers can wait for a later answer of one service at the same time.
pub const MOST_WAITING: usize = 8;

/// The request that every service answers by itself, with its version.
const VERSION_REQUEST: u32 = 0;

/// How often a request that can be repeated is sent, while the service restarts again
/// and again.
const MOST_TRIES: u32 = 5;

/// Why a request to a service has failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallError {
    /// The kernel could not deliver the request or the reply.
    Kernel(Error),
    /// The service does not know this request. It may have an older version.
    UnknownRequest,
    /// One side has sent a message that the other one does not understand.
    BadMessage,
    /// Too many callers already wait for an answer of the service.
    Busy,
}

/// Lets `?` turn an error of the kernel into this type.
impl From<Error> for CallError {
    fn from(error: Error) -> CallError {
        CallError::Kernel(error)
    }
}

impl fmt::Display for CallError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            CallError::Kernel(error) => error.fmt(f),
            CallError::UnknownRequest => f.write_str("the service does not know this request"),
            CallError::BadMessage => f.write_str("the message has the wrong form"),
            CallError::Busy => f.write_str("too many callers wait for the service"),
        }
    }
}

/// Collects the bytes of a message.
#[derive(Debug)]
pub struct Writer {
    data: [u8; LARGEST_MESSAGE],
    length: usize,
}

impl Writer {
    /// An empty message.
    pub const fn new() -> Writer {
        Writer {
            data: [0; LARGEST_MESSAGE],
            length: 0,
        }
    }

    /// A message with this data. Longer data is cut off, but the kernel carries none.
    pub fn copy_of(data: &[u8]) -> Writer {
        let mut writer = Writer::new();
        let length = data.len().min(LARGEST_MESSAGE);
        writer.data[..length].copy_from_slice(&data[..length]);
        writer.length = length;
        writer
    }

    /// The bytes that were collected so far.
    pub fn data(&self) -> &[u8] {
        &self.data[..self.length]
    }

    /// Adds the bytes of a value at the end. The tool that generates the code has
    /// checked that all fields fit.
    pub fn put<const N: usize>(&mut self, bytes: [u8; N]) {
        self.data[self.length..self.length + N].copy_from_slice(&bytes);
        self.length += N;
    }

    /// Makes the collected bytes the data of a message.
    pub fn finish(&self, message: &mut Message) -> Result<(), Error> {
        message.set_data(&self.data[..self.length])
    }
}

impl Default for Writer {
    fn default() -> Writer {
        Writer::new()
    }
}

/// Takes the values out of a message one after another. If the message is too short,
/// the missing values are 0, and [`finish`](Reader::finish) reports it.
#[derive(Debug)]
pub struct Reader<'a> {
    data: &'a [u8],
    failed: bool,
}

impl<'a> Reader<'a> {
    /// Starts at the first byte of the data.
    pub fn new(data: &'a [u8]) -> Reader<'a> {
        Reader {
            data,
            failed: false,
        }
    }

    /// Starts behind the result at the beginning of a reply.
    pub fn reply(message: &'a Message) -> Reader<'a> {
        let mut reader = Reader::new(message.data());
        reader.take::<4>();
        reader
    }

    /// Takes the bytes of the next value.
    pub fn take<const N: usize>(&mut self) -> [u8; N] {
        match self.data.split_first_chunk() {
            Some((bytes, rest)) => {
                self.data = rest;
                *bytes
            }
            None => {
                self.failed = true;
                [0; N]
            }
        }
    }

    /// Checks that the message contained exactly the values that were taken.
    pub fn finish(&self) -> Result<(), CallError> {
        if self.failed || !self.data.is_empty() {
            return Err(CallError::BadMessage);
        }
        Ok(())
    }
}

/// A reply to a caller that has stopped waiting is not an error for a service.
pub fn unless_gone(result: Result<(), Error>) -> Result<(), Error> {
    match result {
        Err(Error::CallerGone) => Ok(()),
        result => result,
    }
}

/// Asks a service for its major and minor version. Every service answers this, whatever
/// its interface is. With a time limit, a service that hangs is noticed.
pub fn version(channel: &Channel, limit: Option<Duration>) -> Result<(u16, u16), CallError> {
    let mut request = Writer::new();
    request.put(VERSION_REQUEST.to_le_bytes());
    let mut message = Message::new();
    call(channel, &request, true, limit, &mut message)?;
    let mut reply = Reader::reply(&message);
    let major = u16::from_le_bytes(reply.take());
    let minor = u16::from_le_bytes(reply.take());
    reply.finish()?;
    Ok((major, minor))
}

/// Sends a request and waits for the reply, which replaces the message. A request that
/// can be repeated is sent again if the service disappears while it works on it. With
/// a time limit, the caller does not wait forever for a service that hangs.
pub fn call(
    channel: &Channel,
    request: &Writer,
    repeatable: bool,
    limit: Option<Duration>,
    message: &mut Message,
) -> Result<(), CallError> {
    let tries = if repeatable { MOST_TRIES } else { 1 };
    let mut result = Err(Error::ServiceGone);
    for _ in 0..tries {
        request.finish(message)?;
        result = channel.call(message, limit);
        if result != Err(Error::ServiceGone) {
            break;
        }
    }
    result?;
    let mut reply = Reader::new(message.data());
    match u32::from_le_bytes(reply.take()) {
        OK if !reply.failed => Ok(()),
        UNKNOWN_REQUEST => Err(CallError::UnknownRequest),
        BUSY => Err(CallError::Busy),
        _ => Err(CallError::BadMessage),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_in_a_message() {
        let mut writer = Writer::new();
        writer.put(0x1234_u16.to_le_bytes());
        writer.put([1]);
        writer.put((-5_i64).to_le_bytes());
        let mut message = Message::new();
        writer.finish(&mut message).unwrap();
        assert_eq!(message.data().len(), 11);
        assert_eq!(message.data()[..3], [0x34, 0x12, 1]);

        let mut reader = Reader::new(message.data());
        assert_eq!(u16::from_le_bytes(reader.take()), 0x1234);
        assert_eq!(reader.take::<1>(), [1]);
        assert_eq!(
            reader.finish(),
            Err(CallError::BadMessage),
            "values are left"
        );
        assert_eq!(i64::from_le_bytes(reader.take()), -5);
        assert_eq!(reader.finish(), Ok(()));
        assert_eq!(reader.take::<1>(), [0]);
        assert_eq!(reader.finish(), Err(CallError::BadMessage), "too short");
    }
}
