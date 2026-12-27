// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Uses memory that grows: a long list, a text, many small pieces, and a piece that
//! has to start at a certain kind of address. What is given back must be used again.

#![no_std]
#![no_main]
#![forbid(unsafe_code)]

extern crate alloc;

use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use larix::println;

larix::main!(main);

/// A value that has to start at the start of a page.
#[repr(align(4096))]
struct Page([u8; 4096]);

/// Does everything once. Returns how many answers were wrong.
fn round() -> u32 {
    let mut wrong = 0;

    // A list that grows by itself moves to a larger place again and again.
    let mut numbers = Vec::new();
    for number in 0..500_000_u64 {
        numbers.push(number);
    }
    wrong += u32::from(numbers.iter().sum::<u64>() != 499_999 * 500_000 / 2);

    let mut text = String::new();
    for number in 0..1000 {
        text += &format!("{number},");
    }
    wrong += u32::from(text.len() != 3890 || !text.ends_with("998,999,"));

    // Many small pieces, of which every second one goes away and comes back.
    let mut pieces: Vec<Option<Box<[u8; 1000]>>> = Vec::new();
    for number in 0..1000 {
        pieces.push(Some(Box::new([number as u8; 1000])));
    }
    for piece in pieces.iter_mut().step_by(2) {
        *piece = None;
    }
    for (number, piece) in pieces.iter_mut().enumerate().step_by(2) {
        *piece = Some(Box::new([number as u8; 1000]));
    }
    let right = |(number, piece): (usize, &Option<Box<[u8; 1000]>>)| {
        piece
            .as_ref()
            .is_some_and(|piece| piece.iter().all(|byte| *byte == number as u8))
    };
    wrong += u32::from(!pieces.iter().enumerate().all(right));

    let page = Box::new(Page([7; 4096]));
    wrong += u32::from(!starts_a_page(core::ptr::from_ref(&*page).cast()));
    wrong += u32::from(page.0[4095] != 7);
    wrong
}

/// Whether an address is the start of a page.
fn starts_a_page(address: *const u8) -> bool {
    address.align_offset(4096) == 0
}

fn main() {
    let mut wrong = round();
    // Everything is given back now. The second time needs no more memory.
    let size = larix::heap_size();
    wrong += round();
    wrong += u32::from(larix::heap_size() != size);
    match wrong {
        0 => println!(
            "grower: memory grows and is used again, {} KiB from the kernel",
            size / 1024
        ),
        wrong => println!("grower: WRONG RESULT in {wrong} answers"),
    }
}
