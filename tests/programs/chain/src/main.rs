// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Checks whom the supervisor ends when a service does not answer because it waits
//! for the service below it, and when it hangs by itself.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use interfaces::relay::Client;
use larix::protocol::CallError;
use larix::{Channel, Error, Handle, println};

larix::main!(main);

fn main() {
    match run() {
        Ok(0) => println!("chain: the supervisor ended the right services"),
        Ok(wrong) => println!("chain: WRONG RESULT in {wrong} answers"),
        Err(error) => println!("chain: WRONG RESULT: {error}"),
    }
}

/// Returns how many answers were wrong.
fn run() -> Result<u32, CallError> {
    let relay = Client::new(Channel::from(Handle::from_start(1)));
    let mut wrong = 0;
    let mut expect = |right: bool, what: &str| {
        if !right {
            println!("chain: WRONG RESULT for {what}");
            wrong += 1;
        }
    };

    let first = relay.life()?;
    let below = relay.through()?;
    expect(below.done, "an answer through the service");

    // The service below holds its answer back, but still answers the supervisor.
    // The one in the middle waits for it and answers nobody. The supervisor ends
    // the one below. Its new process answers, and the one in the middle goes on.
    expect(relay.block()?, "telling the service below to hold back");
    let after = relay.through()?;
    expect(after.done, "an answer after the service below was ended");
    expect(
        after.number != below.number,
        "a new process of the service below",
    );
    expect(
        relay.life()? == first,
        "the same process of the service that waited",
    );

    // The service in the middle hangs by itself. The supervisor tries the one below
    // once more, and then ends the one that hangs.
    let gone = Err(CallError::Kernel(Error::ServiceGone));
    expect(relay.hang() == gone, "a request to a service that hangs");
    expect(
        relay.life()? != first,
        "a new process of the service that hung",
    );
    expect(relay.through()?.done, "an answer through the new process");
    Ok(wrong)
}
