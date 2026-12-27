// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! The shell: it reads lines and runs the programs that they name.
//!
//! A line is the name of a program and its arguments, with spaces between them. A
//! name without a slash stands for the file with this name in /bin. The shell waits
//! until the program has ended.
//!
//! - "A | B" runs two programs at the same time. What A writes to its output, B
//!   reads from its input. Up to four programs can be connected like this.
//! - "> PATH" sends the output of the last program into a file, which is created or
//!   replaced. ">> PATH" writes behind the end of the file.
//! - "< PATH" lets the first program read a file as its input.
//! - Quotes keep spaces in one argument: "two words". A backslash takes the next
//!   character as it is.
//! - A line that starts with "#" is a comment.
//!
//! Five commands are a part of the shell itself: "echo" writes its arguments, "cd"
//! changes the current directory, "pwd" writes it, "help" lists what the shell can
//! do, and "exit" ends the shell. The
//! prompt shows the current directory.
//!
//! Ctrl+C ends the programs of the line that is running. The console tells the shell
//! that it was typed, because only the shell knows which programs it has started.
//!
//! Started with the path of a file, the shell reads its lines from this file and
//! shows no prompt.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use core::time::Duration;

use larix::{Channel, End, Message, Process, Received};
use unix::{Error, File, LONGEST_LINE, LONGEST_PATH, Lines, eprintln};

larix::main!(main);

const PROMPT: &[u8] = b"> ";
const PROGRAMS: &str = "/bin/";
const MOST_WORDS: usize = 16;
const MOST_COMMANDS: usize = 4;
/// Words and signs together.
const MOST_TOKENS: usize = 24;

const HELP: &str = "\
A line is a program and its arguments. Programs are in /bin: ls /bin lists them.
  A | B      B reads what A writes
  > FILE     the output goes into a file, >> FILE behind its end
  < FILE     the input comes from a file
  \"a b\"      quotes keep spaces in one argument
  Ctrl+C     stops the programs of the line, Ctrl+D ends the input
Inside the shell: cd, pwd, echo, help, exit. shutdown switches the machine off.
ps lists the processes, kill ends the one with a number, and top shows who is busy.
";

/// The bit of the notification for Ctrl+C. The lower bits stand for the programs of
/// a line, which the kernel reports when they end.
const INTERRUPT: u64 = 1 << 63;

/// Takes the notifications that are waiting. Returns whether Ctrl+C was among them.
fn take_interrupt(events: &Channel) -> bool {
    let mut message = Message::new();
    let mut found = false;
    while let Ok(Received::Notification(bits)) = events.receive(&mut message, Some(Duration::ZERO))
    {
        found |= bits & INTERRUPT != 0;
    }
    found
}

/// A pipe between two commands of a line. The shell keeps both ends, to close each
/// one when the command that uses it has ended.
struct Pipe {
    reading: Option<File>,
    writing: Option<File>,
}

/// A piece of a line: a word, or a sign such as "|".
#[derive(Clone, Copy, Default)]
struct Token {
    /// Where its text is, after the quotes are gone.
    start: usize,
    end: usize,
    /// A piece with a quote or a backslash in it is always a word, also if it looks
    /// like a sign.
    quoted: bool,
}

/// Cuts a line into its pieces. Spaces separate them, except inside quotes. Single
/// quotes keep everything as it is. In double quotes and outside of quotes, a
/// backslash takes the next character as it is. The text of the pieces goes into the
/// buffer, without the quotes and backslashes.
///
/// Returns the number of pieces, or what is wrong with the line.
fn split(
    line: &str,
    text: &mut [u8; LONGEST_LINE],
    tokens: &mut [Token; MOST_TOKENS],
) -> Result<usize, &'static str> {
    let mut count = 0;
    let mut length = 0;
    let mut current: Option<Token> = None;
    let mut quote = None;
    let mut bytes = line.bytes();
    while let Some(byte) = bytes.next() {
        let literal = match (quote, byte) {
            (Some(open), byte) if byte == open => {
                quote = None;
                continue;
            }
            (Some(b'\''), byte) => byte,
            (_, b'\\') => bytes.next().unwrap_or(b'\\'),
            (Some(_), byte) => byte,
            (None, b'\'' | b'"') => {
                quote = Some(byte);
                current.get_or_insert(Token {
                    start: length,
                    end: length,
                    quoted: true,
                });
                continue;
            }
            (None, byte) if byte.is_ascii_whitespace() => {
                if let Some(token) = current.take() {
                    *tokens.get_mut(count).ok_or("the line has too many words")? = token;
                    count += 1;
                }
                continue;
            }
            // A comment goes on to the end of the line.
            (None, b'#') if current.is_none() && count == 0 => break,
            (None, byte) => byte,
        };
        let token = current.get_or_insert(Token {
            start: length,
            end: length,
            quoted: false,
        });
        token.quoted |= quote.is_some() || byte == b'\\';
        text[length] = literal;
        length += 1;
        token.end = length;
    }
    if quote.is_some() {
        return Err("a quote is not closed");
    }
    if let Some(token) = current {
        *tokens.get_mut(count).ok_or("the line has too many words")? = token;
        count += 1;
    }
    Ok(count)
}

/// A line, taken apart: the words of each command, the file for the input of the
/// first one, and the file for the output of the last one.
struct Line<'a> {
    words: [&'a str; MOST_WORDS],
    /// Where the words of each command start and end.
    commands: [(usize, usize); MOST_COMMANDS],
    count: usize,
    source: Option<&'a str>,
    target: Option<&'a str>,
    /// Whether the output goes behind the end of the file, and not in its place.
    append: bool,
}

impl<'a> Line<'a> {
    /// Returns `None` for a line without a command, and for a wrong one after saying
    /// what is wrong.
    fn parse(text: &'a [u8], tokens: &[Token]) -> Option<Line<'a>> {
        let mut parsed = Line {
            words: [""; MOST_WORDS],
            commands: [(0, 0); MOST_COMMANDS],
            count: 0,
            source: None,
            target: None,
            append: false,
        };
        let mut word_count = 0;
        let mut start = 0;
        let mut tokens = tokens.iter();
        while let Some(token) = tokens.next() {
            let word = core::str::from_utf8(&text[token.start..token.end]).unwrap_or("");
            let sign = if token.quoted { "" } else { word };
            if matches!(sign, ">" | ">>" | "<") {
                let Some(path) = tokens.next() else {
                    eprintln!("shell: a path is missing after {sign}");
                    return None;
                };
                let path = core::str::from_utf8(&text[path.start..path.end]).unwrap_or("");
                if sign == "<" {
                    parsed.source = Some(path);
                } else {
                    parsed.target = Some(path);
                    parsed.append = sign == ">>";
                }
            } else if sign == "|" {
                if start == word_count || parsed.count + 1 == MOST_COMMANDS {
                    eprintln!("shell: a command is missing before |, or there are too many");
                    return None;
                }
                parsed.commands[parsed.count] = (start, word_count);
                parsed.count += 1;
                start = word_count;
            } else if word_count == MOST_WORDS {
                eprintln!("shell: the line has too many words");
                return None;
            } else {
                parsed.words[word_count] = word;
                word_count += 1;
            }
        }
        if start == word_count {
            if parsed.count != 0 || parsed.target.is_some() || parsed.source.is_some() {
                eprintln!("shell: a command is missing");
            }
            return None;
        }
        parsed.commands[parsed.count] = (start, word_count);
        parsed.count += 1;
        Some(parsed)
    }

    fn command(&self, number: usize) -> &[&'a str] {
        let (start, end) = self.commands[number];
        &self.words[start..end]
    }
}

/// Starts a program. The words are its name and its arguments.
fn start(words: &[&str], input: &File, output: &File) -> Option<Process> {
    let name = words[0];
    let mut path = [0; LONGEST_PATH];
    let folder = if name.contains('/') { "" } else { PROGRAMS };
    let length = folder.len() + name.len();
    if length > path.len() {
        eprintln!("shell: {name}: the name is too long");
        return None;
    }
    path[..folder.len()].copy_from_slice(folder.as_bytes());
    path[folder.len()..length].copy_from_slice(name.as_bytes());
    let path = core::str::from_utf8(&path[..length]).ok()?;

    match unix::start(path, words, input, output, &unix::errors()) {
        Ok(process) => Some(process),
        Err(Error::NotFound) => {
            eprintln!("shell: {name}: there is no such program");
            None
        }
        Err(error) => {
            eprintln!("shell: {name}: {error}");
            None
        }
    }
}

/// Writes the words to the output, with one space between them.
fn echo(words: &[&str], output: &mut File) {
    let mut write = || -> Result<(), Error> {
        for (number, word) in words.iter().enumerate() {
            if number != 0 {
                output.write(b" ")?;
            }
            output.write(word.as_bytes())?;
        }
        output.write(b"\n")
    };
    if let Err(error) = write() {
        eprintln!("shell: echo: {error}");
    }
}

/// Creates the file for the output of a command, in place of one that exists.
fn output_file(path: &str) -> Result<File, Error> {
    // This fails if there is no such file yet, which is as good.
    let _ = unix::remove(path);
    unix::create(path)
}

/// Closes the ends of pipes that a command has used: the one it wrote to, so that
/// the next command sees the end of its input, and the one it read from, so that the
/// command before it does not write for nobody.
fn close_ends(pipes: &mut [Pipe], command: usize) {
    if let Some(end) = pipes.get_mut(command).and_then(|pipe| pipe.writing.take()) {
        let _ = end.close();
    }
    if command > 0
        && let Some(end) = pipes[command - 1].reading.take()
    {
        let _ = end.close();
    }
}

/// Runs the commands of a line, connected by pipes, and waits until all have ended.
/// The notifications about their ends and about Ctrl+C arrive in the channel.
fn run(
    line: &Line,
    first_input: &File,
    last_output: &mut File,
    events: &Channel,
) -> Result<(), Error> {
    let mut pipes: [Pipe; MOST_COMMANDS - 1] = core::array::from_fn(|_| Pipe {
        reading: None,
        writing: None,
    });
    let pipes = &mut pipes[..line.count - 1];
    for pipe in pipes.iter_mut() {
        let (reading, writing) = unix::pipe()?;
        *pipe = Pipe {
            reading: Some(reading),
            writing: Some(writing),
        };
    }

    let mut processes: [Option<Process>; MOST_COMMANDS] = [const { None }; MOST_COMMANDS];
    for number in 0..line.count {
        let words = line.command(number);
        let is_last = number + 1 == line.count;
        if matches!(words[0], "echo" | "pwd" | "help") {
            let mut directory = [0; LONGEST_PATH];
            let output = match pipes.get_mut(number).and_then(|pipe| pipe.writing.as_mut()) {
                Some(output) => output,
                None => &mut *last_output,
            };
            match words[0] {
                "echo" => echo(&words[1..], output),
                "pwd" => echo(&[unix::current_directory(&mut directory)], output),
                _ => {
                    let _ = output.write(HELP.as_bytes());
                }
            }
            close_ends(pipes, number);
            continue;
        }
        let input = match number {
            0 => Some(first_input),
            _ => pipes[number - 1].reading.as_ref(),
        };
        let output = match is_last {
            true => Some(&*last_output),
            false => pipes[number].writing.as_ref(),
        };
        let process = match (input, output) {
            (Some(input), Some(output)) => start(words, input, output),
            _ => None,
        };
        match process {
            Some(process) => {
                process.watch(events, 1 << number)?;
                processes[number] = Some(process);
            }
            None => close_ends(pipes, number),
        }
    }

    let mut message = Message::new();
    let mut interrupted = false;
    while processes.iter().any(Option::is_some) {
        let Received::Notification(bits) = events.receive(&mut message, None)? else {
            continue;
        };
        if bits & INTERRUPT != 0 {
            interrupted = true;
            for process in processes.iter().flatten() {
                let _ = process.end();
            }
        }
        for (number, place) in processes.iter_mut().enumerate() {
            if bits & (1 << number) == 0 {
                continue;
            }
            if let Some(process) = place.take() {
                let name = line.command(number)[0];
                match process.wait() {
                    Ok(End::Exit(0)) => {}
                    // How a program ends after Ctrl+C says nothing.
                    Ok(_) if interrupted => {}
                    Ok(end) => eprintln!("shell: {name} {end}"),
                    Err(error) => eprintln!("shell: {name}: {error}"),
                }
                close_ends(pipes, number);
            }
        }
    }
    Ok(())
}

/// Carries out one line. Returns false if the line ends the shell.
fn carry_out(line: &str, events: &Channel) -> bool {
    let mut text = [0; LONGEST_LINE];
    let mut tokens = [Token::default(); MOST_TOKENS];
    let count = match split(line, &mut text, &mut tokens) {
        Ok(count) => count,
        Err(wrong) => {
            eprintln!("shell: {wrong}");
            return true;
        }
    };
    let Some(line) = Line::parse(&text, &tokens[..count]) else {
        return true;
    };
    if line.count == 1 && line.command(0)[0] == "exit" {
        return false;
    }
    // This changes the shell itself, so it cannot be a part of a row of programs.
    if line.count == 1 && line.command(0)[0] == "cd" {
        let path = line.command(0).get(1).copied().unwrap_or("/");
        if let Err(error) = unix::change_directory(path) {
            eprintln!("shell: cd: {path}: {error}");
        }
        return true;
    }

    let input = match line.source.map(|path| unix::open(path, false)) {
        None => unix::input(),
        Some(Ok(file)) => file,
        Some(Err(error)) => {
            eprintln!("shell: {}: {error}", line.source.unwrap_or(""));
            return true;
        }
    };
    let opened = line.target.map(|path| match line.append {
        true => unix::append(path),
        false => output_file(path),
    });
    match opened {
        None | Some(Ok(_)) => {
            let mut output = opened.and_then(Result::ok).unwrap_or_else(unix::output);
            if let Err(error) = run(&line, &input, &mut output, events) {
                eprintln!("shell: {error}");
            }
            if line.target.is_some() {
                let _ = output.close();
            }
        }
        Some(Err(error)) => eprintln!("shell: {}: {error}", line.target.unwrap_or("")),
    }
    if line.source.is_some() {
        let _ = input.close();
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
    let Ok(events) = Channel::create() else {
        eprintln!("shell: cannot create a channel");
        larix::exit(1);
    };
    if script.is_none() {
        // An input that is not the console refuses this, and then there is no Ctrl+C.
        let _ = unix::watch_interrupt(&events, INTERRUPT);
    }
    loop {
        if script.is_none() {
            // A Ctrl+C from before this prompt is over. A program that has asked for
            // single keys and has not switched back cannot spoil the next line.
            take_interrupt(&events);
            let _ = unix::console_raw(false);
            let mut directory = [0; LONGEST_PATH];
            let mut output = unix::output();
            let _ = output.write(unix::current_directory(&mut directory).as_bytes());
            let _ = output.write(PROMPT);
        }
        let length = match lines.next_line(&mut line) {
            Ok(Some(length)) => length,
            // After Ctrl+C, the console says that the input has ended, which is not so.
            Ok(None) if take_interrupt(&events) => continue,
            Ok(None) => break,
            Err(error) => {
                eprintln!("shell: cannot read the next line: {error}");
                larix::exit(1);
            }
        };
        match core::str::from_utf8(&line[..length]) {
            Ok(line) => {
                if !carry_out(line, &events) {
                    break;
                }
            }
            Err(_) => eprintln!("shell: the line is no text"),
        }
    }
}
