// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Starts the program `teller` from the disk, as a shell will do it: with arguments,
//! and with its input, its output and its place for errors. The second time, the
//! output of the program goes into a file.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use larix::{End, println};
use unix::{Error, File};

larix::main!(main);

const PROGRAM: &str = "/bin/teller";
const ARGUMENTS: [&str; 3] = ["teller", "one", "two words"];
const OUTPUT: &str = "/notes/output";
/// What the program writes to its output with these arguments.
const EXPECTED: &[u8] = b"teller: argument 0 is teller\n\
    teller: argument 1 is one\n\
    teller: argument 2 is two words\n";

fn main() {
    match run() {
        Ok(0) => println!("launcher: the program ran as it was started"),
        Ok(wrong) => println!("launcher: WRONG RESULT in {wrong} answers"),
        Err(error) => println!("launcher: WRONG RESULT: {error}"),
    }
}

/// Starts the program with this output and waits for it. Returns whether it ended
/// with its own result.
fn run_with(output: &File) -> Result<bool, Error> {
    let process = unix::start(PROGRAM, &ARGUMENTS, &unix::input(), output, &unix::errors())?;
    Ok(process.wait()? == End::Exit(7))
}

/// Returns how many answers were wrong.
fn run() -> Result<u32, Error> {
    let mut wrong = 0;
    wrong += u32::from(!run_with(&unix::output())?);

    let file = unix::create(OUTPUT)?;
    wrong += u32::from(!run_with(&file)?);
    file.close()?;
    let mut content = [0; 200];
    let mut file = unix::open(OUTPUT, false)?;
    let count = file.read(&mut content)?;
    file.close()?;
    wrong += u32::from(content[..count] != *EXPECTED);

    let missing = unix::start(
        "/bin/missing",
        &[],
        &unix::input(),
        &unix::output(),
        &unix::errors(),
    );
    wrong += u32::from(missing.err() != Some(Error::NotFound));
    // A file that is no program.
    let text = unix::start(
        "/hello.txt",
        &[],
        &unix::input(),
        &unix::output(),
        &unix::errors(),
    );
    wrong += u32::from(!matches!(text, Err(Error::Program(_))));
    Ok(wrong)
}
