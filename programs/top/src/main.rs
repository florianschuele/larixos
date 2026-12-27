// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Shows the running processes again and again, the one that uses the CPU most at
//! the top. The arrow keys choose a process, the key k ends it, and the key q ends
//! this program. With a number as its argument, it only shows the list that many
//! times and ends by itself.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use core::time::Duration;

use unix::{ProcessEntry, println};

larix::main!(main);

const MOST_PROCESSES: usize = 64;
/// More do not fit on a screen for sure.
const MOST_SHOWN: usize = 20;
const TIME_BETWEEN: Duration = Duration::from_secs(1);
const TIME_BETWEEN_KEYS: Duration = Duration::from_millis(100);

/// To the upper left corner, and everything erased.
const CLEAR: &str = "\x1b[H\x1b[2J";

/// A process, and for how long it has used the CPU since the list before.
#[derive(Clone, Copy)]
struct Row {
    process: ProcessEntry,
    used: Duration,
}

/// Fills in the processes of now. Returns how many there are.
fn read(rows: &mut [Option<Row>; MOST_PROCESSES], before: &[Option<Row>; MOST_PROCESSES]) -> usize {
    let mut count = 0;
    let mut after = 0;
    while count < MOST_PROCESSES {
        let Ok(Some(process)) = unix::process_after(after) else {
            break;
        };
        after = process.number;
        // A process that was not there before has used all of its time since then.
        let earlier = before
            .iter()
            .flatten()
            .find(|row| row.process.number == process.number)
            .map_or(Duration::ZERO, |row| row.process.time);
        rows[count] = Some(Row {
            process,
            used: process.time.saturating_sub(earlier),
        });
        count += 1;
    }
    for row in &mut rows[count..] {
        *row = None;
    }
    count
}

/// Puts the processes in the order in which they are shown: the one that has used
/// the CPU most comes first.
fn sort(rows: &mut [Option<Row>; MOST_PROCESSES], count: usize) {
    rows[..count].sort_unstable_by_key(|row| {
        row.map(|row| (core::cmp::Reverse(row.used), row.process.number))
    });
}

/// Shows the list. The chosen process has a mark in front of it.
fn show(
    rows: &[Option<Row>; MOST_PROCESSES],
    count: usize,
    interval: Duration,
    chosen: Option<u64>,
) {
    println!(
        "{CLEAR}top: {count} processes, {} s since the start, q ends",
        larix::now().as_secs()
    );
    println!(
        "  {:>4} {:>4} {:>5} {:>9} {:>10}  NAME",
        "ID", "PRIO", "CPU%", "MEMORY", "TIME"
    );
    for row in rows.iter().flatten().take(MOST_SHOWN) {
        let process = &row.process;
        // In tenths of a percent of the time since the list before.
        let share = match interval.as_micros() {
            0 => 0,
            interval => row.used.as_micros() * 1000 / interval,
        };
        let time = process.time.as_millis();
        let mark = if chosen == Some(process.number) {
            '>'
        } else {
            ' '
        };
        println!(
            "{mark} {:>4} {:>4} {:>3}.{} {:>7} K {:>6}.{:03} s  {}",
            process.number,
            process.priority,
            share / 10,
            share % 10,
            process.memory / 1024,
            time / 1000,
            time % 1000,
            process.name.as_str()
        );
    }
    if chosen.is_some() {
        println!("arrows choose a process, k ends it");
    }
}

/// What the person at the keyboard wants.
enum Key {
    Quit,
    Up,
    Down,
    End,
}

/// The keys that were typed and not looked at yet. Several can arrive at once.
struct Keys {
    bytes: [u8; 32],
    start: usize,
    end: usize,
}

impl Keys {
    /// Takes the next key that means something out of the waiting bytes.
    fn next(&mut self) -> Option<Key> {
        while self.start < self.end {
            let waiting = &self.bytes[self.start..self.end];
            // The arrows arrive as three bytes, the others as one.
            let (key, length) = if waiting.starts_with(b"\x1b[A") {
                (Some(Key::Up), 3)
            } else if waiting.starts_with(b"\x1b[B") {
                (Some(Key::Down), 3)
            } else {
                let key = match waiting[0] {
                    b'q' => Some(Key::Quit),
                    b'k' => Some(Key::End),
                    _ => None,
                };
                (key, 1)
            };
            self.start += length;
            if key.is_some() {
                return key;
            }
        }
        None
    }

    /// Waits for a key, but not longer than until this time. Returns `None` when the
    /// time is over.
    fn wait(&mut self, until: Duration) -> Option<Key> {
        loop {
            if let Some(key) = self.next() {
                return Some(key);
            }
            if larix::now() >= until {
                return None;
            }
            self.start = 0;
            self.end = unix::take_keys(&mut self.bytes).unwrap_or(0);
            if self.end == 0 {
                larix::sleep(TIME_BETWEEN_KEYS);
            }
        }
    }
}

/// The number of the process that is shown this many lines from the chosen one.
fn neighbour(rows: &[Option<Row>; MOST_PROCESSES], count: usize, chosen: u64, down: bool) -> u64 {
    let shown = count.min(MOST_SHOWN);
    let at = rows[..shown]
        .iter()
        .position(|row| row.is_some_and(|row| row.process.number == chosen));
    let next = match (at, down) {
        (Some(at), true) => (at + 1).min(shown.saturating_sub(1)),
        (Some(at), false) => at.saturating_sub(1),
        (None, _) => 0,
    };
    rows[next].map_or(chosen, |row| row.process.number)
}

fn main() {
    let rounds: Option<u32> = larix::arguments().nth(1).and_then(|text| text.parse().ok());
    // Keys arrive at once and are not shown. Other kinds of input refuse this, and
    // then there are no keys.
    let _ = unix::console_raw(true);
    let mut before = [None; MOST_PROCESSES];
    let mut rows = [None; MOST_PROCESSES];
    let mut last = larix::now();
    let mut shown = 0;
    // Without the keyboard, there is nothing to choose.
    let mut chosen = None;
    let mut keys = Keys {
        bytes: [0; 32],
        start: 0,
        end: 0,
    };
    'lists: loop {
        let count = read(&mut rows, &before);
        let now = larix::now();
        let interval = if shown == 0 {
            Duration::ZERO
        } else {
            now - last
        };
        before = rows;
        last = now;
        sort(&mut rows, count);
        if rounds.is_none() {
            let still_there = |number| {
                rows.iter()
                    .flatten()
                    .any(|row| row.process.number == number)
            };
            chosen = chosen
                .filter(|number| still_there(*number))
                .or(rows[0].map(|row| row.process.number));
        }
        show(&rows, count, interval, chosen);
        shown += 1;
        if rounds.is_some_and(|rounds| shown >= rounds) {
            break;
        }
        // Until the next list, the keys only change what is chosen.
        let until = now + TIME_BETWEEN;
        while let Some(key) = keys.wait(until) {
            match (key, chosen) {
                (Key::Quit, _) => break 'lists,
                (Key::Up, Some(number)) => chosen = Some(neighbour(&rows, count, number, false)),
                (Key::Down, Some(number)) => chosen = Some(neighbour(&rows, count, number, true)),
                (Key::End, Some(number)) => {
                    let _ = unix::end_process(number);
                    continue 'lists;
                }
                _ => {}
            }
            show(&rows, count, interval, chosen);
        }
    }
    let _ = unix::console_raw(false);
}
