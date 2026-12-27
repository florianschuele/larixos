// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Runs before this library is compiled. It turns the printable ASCII characters of
//! the font, which is in the BDF format, into a table of pixels. The kernel gets the
//! same table for its own text from `tools/bdf-to-c.py`.

use std::path::Path;
use std::{env, fs, process};

const FONT: &str = "../../third_party/spleen/spleen-8x16.bdf";
const FIRST: u32 = 32;
const LAST: u32 = 126;
const HEIGHT: usize = 16;

fn main() {
    println!("cargo::rerun-if-changed={FONT}");
    let text = fs::read_to_string(FONT).unwrap_or_default();
    let mut glyphs = vec![[0_u8; HEIGHT]; (LAST - FIRST + 1) as usize];
    let mut code = 0;
    let mut rows: Option<Vec<u8>> = None;
    let mut found = 0;
    for line in text.lines() {
        let mut words = line.split_whitespace();
        match (words.next(), &mut rows) {
            (Some("ENCODING"), _) => code = words.next().and_then(|w| w.parse().ok()).unwrap_or(0),
            (Some("BITMAP"), _) if (FIRST..=LAST).contains(&code) => rows = Some(Vec::new()),
            (Some("ENDCHAR"), Some(done)) => {
                if done.len() == HEIGHT {
                    glyphs[(code - FIRST) as usize].copy_from_slice(done);
                    found += 1;
                }
                rows = None;
            }
            (Some(row), Some(rows)) => rows.push(u8::from_str_radix(row, 16).unwrap_or(0)),
            _ => {}
        }
    }
    if found != glyphs.len() {
        eprintln!("{FONT}: unexpected font format");
        process::exit(1);
    }
    let code = format!(
        "/// One byte for each line of a character, the leftmost pixel in the highest bit.\n\
         pub static GLYPHS: [[u8; {HEIGHT}]; {}] = {glyphs:?};\n",
        glyphs.len()
    );
    let target = Path::new(&env::var("OUT_DIR").unwrap_or_default()).join("font.rs");
    if let Err(error) = fs::write(&target, code) {
        eprintln!("{}: {error}", target.display());
        process::exit(1);
    }
}
