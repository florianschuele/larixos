// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Makes the service `fragile` fail in three ways, and checks that it is there again
//! each time, behind the same handle.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use interfaces::fragile::Client;
use larix::protocol::CallError;
use larix::{Channel, Error, Handle, println};

larix::main!(main);

fn main() {
    match run() {
        Ok(0) => println!("tester: the service came back each time"),
        Ok(wrong) => println!("tester: WRONG RESULT in {wrong} answers"),
        Err(error) => println!("tester: WRONG RESULT: {error}"),
    }
}

/// Returns how many answers were wrong.
fn run() -> Result<u32, CallError> {
    let fragile = Client::new(Channel::from(Handle::from_start(1)));
    let gone = Err(CallError::Kernel(Error::ServiceGone));
    let mut wrong = 0;
    let mut expect = |right: bool, what: &str| {
        if !right {
            println!("tester: WRONG RESULT for {what}");
            wrong += 1;
        }
    };

    let first = fragile.life()?;
    expect(fragile.life()? == first, "the same process");

    // A request that cannot be repeated fails when the service crashes. The next
    // request waits in the channel until a new process receives it.
    expect(fragile.crash() == gone, "crash during a request");
    let second = fragile.life()?;
    expect(second != first, "a new process after a crash");

    // The service crashes while it works on a request that can be repeated. The
    // caller notices nothing of it, apart from the time it takes.
    fragile.prepare()?;
    let third = fragile.life()?;
    expect(third != second, "a new process after a repeated request");

    // Nobody notices a service that hangs, except for the supervisor.
    expect(fragile.hang() == gone, "request to a service that hangs");
    let fourth = fragile.life()?;
    expect(fourth != third, "a new process after a hang");
    Ok(wrong)
}
