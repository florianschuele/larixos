// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Sends requests to the service `calculator`, through generated code and, to see what
//! happens with wrong messages, also by hand.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use core::time::Duration;

use interfaces::calculator::{Client, DivideReply, MAJOR, MINOR, SwapReply};
use larix::protocol::CallError;
use larix::{Channel, Error, Handle, Message, Rights, println};

larix::main!(main);

fn main() {
    match run() {
        Ok(0) => println!("asker: all answers are right"),
        Ok(wrong) => println!("asker: WRONG RESULT in {wrong} answers"),
        Err(error) => println!("asker: WRONG RESULT: {error}"),
    }
}

/// Sends a message that no generated code would send, and returns the reply.
fn send(channel: &Channel, data: &[u8]) -> Result<[u8; 4], Error> {
    let mut message = Message::new();
    message.set_data(data)?;
    channel.call(&mut message, None)?;
    let mut reply = [0xff; 4];
    if message.data().len() == reply.len() {
        reply.copy_from_slice(message.data());
    }
    Ok(reply)
}

/// Returns how many answers were wrong.
fn run() -> Result<u32, CallError> {
    let channel = Channel::from(Handle::from_start(1));
    let mut wrong = 0;
    let mut expect = |right: bool, what: &str| {
        if !right {
            println!("asker: WRONG RESULT for {what}");
            wrong += 1;
        }
    };

    // The service says so for a request it does not know, one that is too short and
    // one that is too long. Afterwards it still works.
    expect(
        send(&channel, &[99, 0, 0, 0])? == [1, 0, 0, 0],
        "unknown request",
    );
    expect(
        send(&channel, &[1, 0, 0, 0, 5, 0, 0])? == [2, 0, 0, 0],
        "short request",
    );
    expect(
        send(&channel, &[9, 0, 0, 0, 1])? == [2, 0, 0, 0],
        "long request",
    );
    expect(
        send(&channel, &[1, 0])? == [2, 0, 0, 0],
        "request without a number",
    );
    expect(send(&channel, &[])? == [2, 0, 0, 0], "empty request");

    let notifier = Channel::from(channel.handle().copy(Rights::NOTIFY)?);
    let by_hand = Channel::from(channel.handle().copy(Rights::CALL)?);
    let calculator = Client::new(channel);
    expect(calculator.version()? == (MAJOR, MINOR), "version");
    expect((MAJOR, MINOR) == (3, 7), "version in the description");

    expect(calculator.add(2, 3)? == 5, "small sum");
    expect(
        calculator.add(u32::MAX, u32::MAX)? == 0x1_ffff_fffe,
        "large sum",
    );
    let seven = DivideReply {
        possible: true,
        result: -14,
        rest: -2,
    };
    expect(calculator.divide(-100, 7)? == seven, "division");
    expect(!calculator.divide(5, 0)?.possible, "division by zero");
    expect(
        calculator.divide(i64::MIN, 1)?.result == i64::MIN,
        "smallest number",
    );

    let nothing = SwapReply {
        small: 0,
        medium: 0,
        wide: false,
    };
    let something = SwapReply {
        small: 200,
        medium: 60000,
        wide: true,
    };
    expect(calculator.swap(200, 60000, true)? == nothing, "first value");
    expect(calculator.swap(0, 0, false)? == something, "kept value");

    notifier.notify(1 << 9)?;
    notifier.notify(1 << 40)?;
    expect(
        calculator.notifications()? == 1 << 9 | 1 << 40,
        "notifications",
    );

    // A request that waits is answered at once if the service has what it asks for.
    // Otherwise there is no reply until something happens.
    expect(
        calculator.news()? == 1 << 9 | 1 << 40,
        "news that are there",
    );
    let mut message = Message::new();
    message.set_data(&[7, 0, 0, 0])?;
    let waited = by_hand.call(&mut message, Some(Duration::from_millis(50)));
    expect(waited == Err(Error::TimeOver), "news that are not there");

    calculator.stop()?;
    expect(
        calculator.add(1, 1) == Err(CallError::Kernel(Error::ServiceGone)),
        "after the end",
    );
    Ok(wrong)
}
