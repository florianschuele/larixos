// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Writes the lines that contain a text to its output. The first argument is the
//! text, the others are files. Without a file, it reads its input.
//!
//! It ends with the result 0 if it has found a line, with 1 if not, and with 2 after
//! an error.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use unix::{Error, File, LONGEST_LINE, Lines, eprintln};

larix::main!(main);

fn contains(line: &[u8], text: &[u8]) -> bool {
    text.is_empty() || line.windows(text.len()).any(|part| part == text)
}

/// Goes through a file. Returns the file and whether a line was found.
fn search(file: File, text: &[u8], output: &mut File) -> (File, Result<bool, Error>) {
    let mut lines = Lines::new(file);
    let mut line = [0; LONGEST_LINE];
    let mut found = false;
    let result = loop {
        match lines.next_line(&mut line) {
            Ok(Some(length)) if contains(&line[..length], text) => {
                found = true;
                let written = output
                    .write(&line[..length])
                    .and_then(|()| output.write(b"\n"));
                if let Err(error) = written {
                    break Err(error);
                }
            }
            Ok(Some(_)) => {}
            Ok(None) => break Ok(found),
            Err(error) => break Err(error),
        }
    };
    (lines.into_file(), result)
}

fn search_path(path: &str, text: &[u8], output: &mut File) -> Result<bool, Error> {
    let (file, result) = search(unix::open(path, false)?, text, output);
    file.close()?;
    result
}

fn main() {
    let mut arguments = larix::arguments().skip(1);
    let Some(text) = arguments.next() else {
        eprintln!("grep: the text to look for is missing");
        larix::exit(2);
    };
    let mut output = unix::output();
    let mut found = false;
    let mut failed = false;
    let mut paths = arguments.peekable();
    if paths.peek().is_none() {
        match search(unix::input(), text.as_bytes(), &mut output).1 {
            Ok(any) => found = any,
            Err(error) => {
                eprintln!("grep: {error}");
                failed = true;
            }
        }
    }
    for path in paths {
        match search_path(path, text.as_bytes(), &mut output) {
            Ok(any) => found |= any,
            Err(error) => {
                eprintln!("grep: {path}: {error}");
                failed = true;
            }
        }
    }
    larix::exit(if failed { 2 } else { u8::from(!found) });
}
