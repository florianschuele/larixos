// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

use core::time::Duration;

use crate::interface::{self, RECEIVED_CALL};
use crate::{Error, Handle, Message, Rights, time};

/// Carries messages from programs to a service, and its replies back.
#[derive(Debug)]
pub struct Channel(Handle);

impl Channel {
    /// Creates a new channel, in which this program can receive.
    pub fn create() -> Result<Channel, Error> {
        interface::create_channel().map(|number| Channel(Handle::from_start(number)))
    }

    /// The handle, for example to make a copy.
    pub fn handle(&self) -> &Handle {
        &self.0
    }

    /// A second handle for a channel in which this program can receive, with a label.
    /// The program gets the label with every call that uses this handle or a copy of
    /// it, so it knows what the handle stands for. The label cannot be 0.
    pub fn labelled(&self, rights: Rights, label: u64) -> Result<Handle, Error> {
        interface::give_to_self_labelled(self.0.number(), rights.0, label).map(Handle::from_start)
    }

    /// Sends a message and waits for the reply, which replaces the message. Without a
    /// time limit, it waits as long as the service exists.
    pub fn call(&self, message: &mut Message, limit: Option<Duration>) -> Result<(), Error> {
        let _attached = message.prepare();
        interface::call(self.0.number(), &mut message.raw, time::limit(limit))?;
        message.accept();
        Ok(())
    }

    /// Waits for the next message or notification.
    pub fn receive(
        &self,
        message: &mut Message,
        limit: Option<Duration>,
    ) -> Result<Received<'_>, Error> {
        message.prepare();
        let kind = interface::receive(self.0.number(), &mut message.raw, time::limit(limit))?;
        Ok(self.received(kind, message))
    }

    /// Sends the reply to a caller that was set aside.
    pub fn reply_later(&self, caller: Waiting, message: &mut Message) -> Result<(), Error> {
        let _attached = message.prepare();
        interface::reply(self.0.number(), caller.0, &message.raw)
    }

    /// Tells the service that something has happened, without waiting.
    pub fn notify(&self, bits: u64) -> Result<(), Error> {
        interface::notify(self.0.number(), bits)
    }

    fn received(&self, kind: u64, message: &mut Message) -> Received<'_> {
        message.accept();
        if kind == RECEIVED_CALL {
            Received::Call(Caller {
                channel: self,
                number: message.raw.caller,
            })
        } else {
            Received::Notification(message.raw.bits)
        }
    }
}

/// Turns it back into a plain handle, to pass it on.
impl From<Channel> for Handle {
    fn from(object: Channel) -> Handle {
        object.0
    }
}

impl From<Handle> for Channel {
    fn from(handle: Handle) -> Channel {
        Channel(handle)
    }
}

/// What a service has received.
#[derive(Debug)]
pub enum Received<'a> {
    /// A message from someone who waits for a reply.
    Call(Caller<'a>),
    /// Bits from one or more notifications.
    Notification(u64),
}

/// Someone who waits for a reply. Replying uses this value up, so nobody can get two
/// replies.
#[derive(Debug)]
#[must_use = "the caller waits for a reply"]
pub struct Caller<'a> {
    channel: &'a Channel,
    number: u64,
}

/// A caller that a service has set aside, to answer it later.
#[derive(Debug)]
#[must_use = "the caller waits for a reply"]
pub struct Waiting(u64);

impl<'a> Caller<'a> {
    /// Sets the caller aside. The service can receive other messages in the meantime,
    /// and answers with [`Channel::reply_later`].
    pub fn keep(self) -> Waiting {
        Waiting(self.number)
    }

    /// Sends the reply.
    pub fn reply(self, message: &mut Message) -> Result<(), Error> {
        let _attached = message.prepare();
        interface::reply(self.channel.0.number(), self.number, &message.raw)
    }

    /// Sends the reply and waits for the next message. Faster than both on their own. If
    /// the reply fails, it does not wait.
    pub fn reply_and_receive(self, message: &mut Message) -> Result<Received<'a>, Error> {
        let channel = self.channel.0.number();
        let attached = message.prepare();
        if attached.iter().any(Option::is_some) {
            // They must be closed after the reply, and not only after the next message.
            interface::reply(channel, self.number, &message.raw)?;
            drop(attached);
            return self.channel.receive(message, None);
        }
        let kind = interface::reply_and_receive(channel, self.number, &mut message.raw)?;
        Ok(self.channel.received(kind, message))
    }
}
