// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Runs before this library is compiled. It turns every description of an interface
//! into a Rust module.

use std::path::Path;
use std::{env, fs, process};

/// Where the descriptions are: those of the system, and those that only tests use.
const FOLDERS: [&str; 2] = ["../../interfaces", "../../tests/interfaces"];

fn main() {
    let mut code = String::new();
    for folder in FOLDERS {
        println!("cargo::rerun-if-changed={folder}");
        let mut files: Vec<_> = fs::read_dir(folder)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                path.extension()
                    .is_some_and(|extension| extension == "larix")
            })
            .collect();
        files.sort();
        for file in files {
            let text = fs::read_to_string(&file).unwrap_or_default();
            match interface_tool::parse(&text) {
                Ok(interface) => code += &interface_tool::generate(&interface),
                Err(error) => {
                    eprintln!("{}: {error}", file.display());
                    process::exit(1);
                }
            }
        }
    }
    let target = Path::new(&env::var("OUT_DIR").unwrap_or_default()).join("interfaces.rs");
    if let Err(error) = fs::write(&target, code) {
        eprintln!("{}: {error}", target.display());
        process::exit(1);
    }
}
