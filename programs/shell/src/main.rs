// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! The shell: it reads lines and runs the programs that they name.
//!
//! A line is the name of a program and its arguments, with spaces between them. A
//! name without a slash stands for the file with this name in /bin. The shell waits
//! until the program has ended. "> PATH" in a line sends the output of the program
//! into a file, which is created or replaced. A line that starts with "#" is a
//! comment.
//!
//! Two commands are a part of the shell itself: "echo" writes its arguments, and
//! "exit" ends the shell.
//!
//! Started with the path of a file, the shell reads its lines from this file and
//! shows no prompt.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use larix::End;
use unix::{Error, File, eprintln};

larix::main!(main);

const PROMPT: &[u8] = b"> ";
const PROGRAMS: &str = "/bin/";
const LONGEST_LINE: usize = 255;
const MOST_WORDS: usize = 16;
const LONGEST_PATH: usize = 255;

/// Gives out a file line by line. A file on a disk returns as many bytes as are
/// asked for, the console at most one line, so the lines are cut here.
struct Lines {
    file: File,
    /// The bytes that are read and not given out yet are from `start` to `end`.
    read: [u8; 2 * LONGEST_LINE],
    start: usize,
    end: usize,
}

impl Lines {
    fn new(file: File) -> Lines {
        Lines {
            file,
            read: [0; 2 * LONGEST_LINE],
            start: 0,
            end: 0,
        }
    }

    /// Copies the next line into the buffer, without the byte that ends it, and
    /// returns its length. Returns `None` at the end of the file. A line that is too
    /// long comes in several pieces.
    fn next(&mut self, line: &mut [u8; LONGEST_LINE]) -> Result<Option<usize>, Error> {
        loop {
            let waiting = &self.read[self.start..self.end];
            let found = waiting.iter().position(|&byte| byte == b'\n');
            let (length, used) = match found {
                Some(length) if length <= LONGEST_LINE => (length, length + 1),
                None if waiting.len() < LONGEST_LINE => {
                    // The line is not complete yet. Its start moves to the front, so
                    // that there is room for the rest.
                    self.read.copy_within(self.start..self.end, 0);
                    self.end -= self.start;
                    self.start = 0;
                    let count = self.file.read(&mut self.read[self.end..])?;
                    self.end += count;
                    if count != 0 {
                        continue;
                    }
                    // The last line of a file can end without the byte for it.
                    if self.end == 0 {
                        return Ok(None);
                    }
                    (self.end, self.end)
                }
                _ => (LONGEST_LINE, LONGEST_LINE),
            };
            line[..length].copy_from_slice(&self.read[self.start..self.start + length]);
            self.start += used;
            return Ok(Some(length));
        }
    }
}

/// Runs a program and waits for its end. The words are its name and its arguments.
fn run(words: &[&str], output: &File) {
    let name = words[0];
    let mut path = [0; LONGEST_PATH];
    let folder = if name.contains('/') { "" } else { PROGRAMS };
    let length = folder.len() + name.len();
    if length > path.len() {
        eprintln!("shell: {name}: the name is too long");
        return;
    }
    path[..folder.len()].copy_from_slice(folder.as_bytes());
    path[folder.len()..length].copy_from_slice(name.as_bytes());
    let Ok(path) = core::str::from_utf8(&path[..length]) else {
        return;
    };

    let started = unix::start(path, words, &unix::input(), output, &unix::errors());
    match started.map(|process| process.wait()) {
        Ok(Ok(End::Exit(0))) => {}
        Ok(Ok(end)) => eprintln!("shell: {name} {end}"),
        Ok(Err(error)) => eprintln!("shell: {name}: {error}"),
        Err(Error::NotFound) => eprintln!("shell: {name}: there is no such program"),
        Err(error) => eprintln!("shell: {name}: {error}"),
    }
}

/// Writes the words to the output, with one space between them.
fn echo(words: &[&str], output: &mut File) -> Result<(), Error> {
    for (number, word) in words.iter().enumerate() {
        if number != 0 {
            output.write(b" ")?;
        }
        output.write(word.as_bytes())?;
    }
    output.write(b"\n")
}

/// Creates the file for the output of a command, in place of one that exists.
fn output_file(path: &str) -> Result<File, Error> {
    // This fails if there is no such file yet, which is as good.
    let _ = unix::remove(path);
    unix::create(path)
}

/// Carries out one line. Returns false if the line ends the shell.
fn carry_out(line: &str) -> bool {
    let mut words = [""; MOST_WORDS];
    let mut count = 0;
    let mut target = None;
    let mut parts = line.split_ascii_whitespace();
    while let Some(word) = parts.next() {
        if word.starts_with('#') && count == 0 && target.is_none() {
            return true;
        }
        if word == ">" {
            let Some(path) = parts.next() else {
                eprintln!("shell: a path is missing after >");
                return true;
            };
            target = Some(path);
        } else if count == MOST_WORDS {
            eprintln!("shell: the line has too many words");
            return true;
        } else {
            words[count] = word;
            count += 1;
        }
    }
    let words = &words[..count];
    let Some(&command) = words.first() else {
        return true;
    };
    if command == "exit" {
        return false;
    }

    let mut output = match target.map(output_file) {
        None => unix::output(),
        Some(Ok(file)) => file,
        Some(Err(error)) => {
            eprintln!("shell: {}: {error}", target.unwrap_or(""));
            return true;
        }
    };
    if command == "echo" {
        if let Err(error) = echo(&words[1..], &mut output) {
            eprintln!("shell: echo: {error}");
        }
    } else {
        run(words, &output);
    }
    if target.is_some() {
        let _ = output.close();
    }
    true
}

fn main() {
    let script = larix::arguments().nth(1);
    let source = match script.map(|path| unix::open(path, false)) {
        None => unix::input(),
        Some(Ok(file)) => file,
        Some(Err(error)) => {
            eprintln!("shell: {}: {error}", script.unwrap_or(""));
            larix::exit(1);
        }
    };
    let mut lines = Lines::new(source);
    let mut line = [0; LONGEST_LINE];
    loop {
        if script.is_none() {
            let _ = unix::output().write(PROMPT);
        }
        let length = match lines.next(&mut line) {
            Ok(Some(length)) => length,
            Ok(None) => break,
            Err(error) => {
                eprintln!("shell: cannot read the next line: {error}");
                larix::exit(1);
            }
        };
        match core::str::from_utf8(&line[..length]) {
            Ok(line) => {
                if !carry_out(line) {
                    break;
                }
            }
            Err(_) => eprintln!("shell: the line is no text"),
        }
    }
}
