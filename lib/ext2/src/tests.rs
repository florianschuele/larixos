// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

//! Reads disks that the usual tools of Linux have created and filled.

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;

/// A disk that is a file in memory.
struct Image(Vec<u8>);

impl Disk for Image {
    fn read(&mut self, sector: u64, data: &mut [u8; SECTOR_SIZE]) -> bool {
        let start = sector as usize * SECTOR_SIZE;
        match self.0.get(start..start + SECTOR_SIZE) {
            Some(content) => {
                data.copy_from_slice(content);
                true
            }
            None => false,
        }
    }

    fn write(&mut self, sector: u64, data: &[u8; SECTOR_SIZE]) -> bool {
        let start = sector as usize * SECTOR_SIZE;
        match self.0.get_mut(start..start + SECTOR_SIZE) {
            Some(content) => {
                content.copy_from_slice(data);
                true
            }
            None => false,
        }
    }
}

fn run(program: &str, arguments: &[&str]) -> Vec<u8> {
    // The tools are outside the search path of normal users on some systems.
    let path = format!(
        "{}:/usr/sbin:/sbin",
        std::env::var("PATH").unwrap_or_default()
    );
    let output = Command::new(program)
        .args(arguments)
        .env("PATH", path)
        .output()
        .unwrap_or_else(|error| panic!("{program} cannot run: {error}"));
    assert!(output.status.success(), "{program} failed: {output:?}");
    output.stdout
}

/// Creates an empty folder for a test.
fn folder() -> PathBuf {
    // The tests run at the same time, so each call needs a folder of its own.
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    let folder = std::env::temp_dir().join(format!(
        "larix-ext2-test-{}-{}",
        std::process::id(),
        CALLS.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&folder).unwrap();
    folder
}

/// Content that is different at every position.
fn content(size: usize, seed: usize) -> Vec<u8> {
    (0..size).map(|i| (i * 31 + i / 256 + seed) as u8).collect()
}

/// The size of a file that needs the second level of block numbers, whatever the size
/// of the blocks is.
const LARGE: usize = 5_000_000;

/// Creates a disk with some files and directories, with tools that we have not
/// written.
fn image(block_size: usize) -> Image {
    let folder = folder();
    let file = |name: &str| folder.join(name).to_str().unwrap().to_string();

    fs::write(file("small"), b"Hello from a file.\n").unwrap();
    fs::write(file("medium"), content(100_000, 1)).unwrap();
    fs::write(file("large"), content(LARGE, 2)).unwrap();
    fs::write(file("empty"), b"").unwrap();
    let mut commands = format!(
        "write {} /empty\nmkdir /notes\nmkdir /notes/old\nwrite {} /hello.txt\nwrite {} /notes/medium\n\
         write {} /notes/old/large\nmkdir /many\n",
        file("empty"),
        file("small"),
        file("medium"),
        file("large")
    );
    for i in 0..300 {
        commands += &format!("write {} /many/file-with-a-long-name-{i}\n", file("small"));
    }
    commands += "rm /many/file-with-a-long-name-7\n";
    fs::write(file("commands"), commands).unwrap();

    let size = format!("-b{block_size}");
    run(
        "mke2fs",
        &["-q", "-t", "ext2", &size, "-F", &file("disk"), "16M"],
    );
    run("debugfs", &["-w", "-f", &file("commands"), &file("disk")]);
    let image = Image(fs::read(file("disk")).unwrap());
    fs::remove_dir_all(&folder).unwrap();
    image
}

fn read_all(volume: &mut Volume<Image>, path: &str) -> Vec<u8> {
    let inode = volume.find(path).unwrap().unwrap();
    let mut data = vec![0xee; inode.size as usize + 10];
    let count = volume.read(&inode, 0, &mut data).unwrap();
    data.truncate(count);
    data
}

fn check_disk(block_size: usize) {
    let mut volume = Volume::open(image(block_size)).unwrap();

    assert_eq!(read_all(&mut volume, "/hello.txt"), b"Hello from a file.\n");
    assert_eq!(read_all(&mut volume, "hello.txt"), b"Hello from a file.\n");
    assert_eq!(read_all(&mut volume, "/notes/medium"), content(100_000, 1));
    assert_eq!(
        read_all(&mut volume, "//notes//old/large"),
        content(LARGE, 2)
    );

    assert_eq!(volume.find("/missing").unwrap(), None);
    assert_eq!(volume.find("/notes/missing/file").unwrap(), None);
    assert_eq!(volume.find("/hello.txt/x"), Err(Error::NotADirectory));
    assert!(volume.find("/").unwrap().unwrap().is_directory());
    assert!(volume.find("/notes/old").unwrap().unwrap().is_directory());
    assert!(volume.find("/hello.txt").unwrap().unwrap().is_file());

    // Parts of a file, across the borders of blocks and behind the end.
    let large = volume.find("/notes/old/large").unwrap().unwrap();
    let expected = content(LARGE, 2);
    for offset in [
        0,
        1,
        1023,
        4095,
        12 * 1024 - 3,
        300_000,
        4_500_000,
        LARGE - 5,
    ] {
        let mut part = [0; 9000];
        let count = volume.read(&large, offset as u64, &mut part).unwrap();
        assert_eq!(count, part.len().min(LARGE - offset));
        assert_eq!(
            part[..count],
            expected[offset..offset + count],
            "at {offset}"
        );
    }
    assert_eq!(volume.read(&large, LARGE as u64, &mut [0; 10]), Ok(0));
    assert_eq!(volume.read(&large, u64::MAX - 5, &mut [0; 10]), Ok(0));

    // A directory with more entries than fit into one block, one of them deleted.
    let many = volume.find("/many").unwrap().unwrap();
    let mut names = Vec::new();
    let mut position = 0;
    while let Some((entry, next)) = volume.entry(&many, position).unwrap() {
        names.push(String::from_utf8(entry.name().to_vec()).unwrap());
        position = next;
    }
    assert_eq!(names.len(), 2 + 299, "{names:?}");
    assert!(names.contains(&".".to_string()) && names.contains(&"..".to_string()));
    assert!(names.contains(&"file-with-a-long-name-299".to_string()));
    assert!(!names.contains(&"file-with-a-long-name-7".to_string()));
    assert_eq!(volume.find("/many/file-with-a-long-name-7").unwrap(), None);
    assert_eq!(
        read_all(&mut volume, "/many/file-with-a-long-name-8"),
        b"Hello from a file.\n"
    );
    assert_eq!(volume.entry(&large, 0).err(), Some(Error::NotADirectory));
}

/// Lets the tools of Linux check a disk that our code has written, and returns what
/// they read from a file on it.
fn checked(volume: &Volume<Image>, path: &str) -> Vec<u8> {
    let folder = folder();
    let disk = folder.join("disk").to_str().unwrap().to_string();
    fs::write(&disk, &volume.disk.0).unwrap();
    run("e2fsck", &["-f", "-n", &disk]);
    let content = run("debugfs", &["-R", &format!("cat {path}"), &disk]);
    fs::remove_dir_all(&folder).unwrap();
    content
}

fn check_writing(block_size: usize) {
    let mut volume = Volume::open(image(block_size)).unwrap();

    // Inside a file, across the border of two blocks.
    let mut expected = content(100_000, 1);
    let mut medium = volume.find("/notes/medium").unwrap().unwrap();
    volume.write(&mut medium, 4090, b"twelve bytes").unwrap();
    expected[4090..4102].copy_from_slice(b"twelve bytes");
    assert_eq!(medium.size, 100_000);

    // Across the end of a file, and far behind it.
    volume
        .write(&mut medium, 99_990, &content(5000, 3))
        .unwrap();
    expected.truncate(99_990);
    expected.extend(content(5000, 3));
    volume.write(&mut medium, 300_000, b"far away").unwrap();
    expected.resize(300_000, 0);
    expected.extend(b"far away");
    assert_eq!(medium.size, 300_008);
    assert_eq!(read_all(&mut volume, "/notes/medium"), expected);
    assert_eq!(checked(&volume, "/notes/medium"), expected);

    // A file that grows from nothing until it needs the second level of block
    // numbers, in pieces that do not end where blocks end.
    let mut empty = volume.find("/empty").unwrap().unwrap();
    let large = content(LARGE, 4);
    for (i, piece) in large.chunks(70_001).enumerate() {
        volume.write(&mut empty, i as u64 * 70_001, piece).unwrap();
    }
    assert_eq!(volume.find("/empty").unwrap().unwrap(), empty);
    assert_eq!(read_all(&mut volume, "/empty"), large);
    assert_eq!(checked(&volume, "/empty"), large);

    // The other files are as they were.
    assert_eq!(read_all(&mut volume, "/notes/old/large"), content(LARGE, 2));

    // Only files can be written, and only up to a size.
    let mut directory = volume.find("/notes").unwrap().unwrap();
    assert_eq!(volume.write(&mut directory, 0, b"x"), Err(Error::NotAFile));
    assert_eq!(
        volume.write(&mut empty, u64::MAX - 2, b"abc"),
        Err(Error::Unsupported("a file this large"))
    );
    assert_eq!(
        volume.write(&mut empty, 1 << 40, b"abc"),
        Err(Error::Unsupported("a file this large"))
    );

    // Until the disk is full. What was written before that stays.
    let mut small = volume.find("/hello.txt").unwrap().unwrap();
    let filler = content(1_000_000, 5);
    let mut offset = 0;
    let result = loop {
        match volume.write(&mut small, offset, &filler) {
            Ok(()) => offset += filler.len() as u64,
            Err(error) => break error,
        }
    };
    assert_eq!(result, Error::Full);
    assert!(small.size > offset && small.size < offset + filler.len() as u64);
    assert_eq!(volume.find("/hello.txt").unwrap().unwrap(), small);
    let on_disk = checked(&volume, "/hello.txt");
    assert_eq!(on_disk.len() as u64, small.size);
    assert_eq!(on_disk[..1_000_000], filler);
    assert_eq!(read_all(&mut volume, "/hello.txt"), on_disk);
    assert_eq!(read_all(&mut volume, "/empty"), large);
}

#[test]
fn small_blocks() {
    check_disk(1024);
}

#[test]
fn large_blocks() {
    check_disk(4096);
}

#[test]
fn writing_small_blocks() {
    check_writing(1024);
}

#[test]
fn writing_large_blocks() {
    check_writing(4096);
}

#[test]
fn other_disks() {
    assert_eq!(Volume::open(Image(vec![0; 100])).err(), Some(Error::Disk));
    assert_eq!(
        Volume::open(Image(vec![0; 8192])).err(),
        Some(Error::NotExt2)
    );

    // A disk on which block numbers point behind its end.
    let mut damaged = image(1024);
    damaged.0.truncate(1_000_000);
    let mut volume = Volume::open(damaged).unwrap();
    assert_eq!(volume.find("/notes/old/large").map(|_| ()), Ok(()));
    let large = volume.find("/notes/old/large").unwrap().unwrap();
    let mut data = vec![0; LARGE];
    assert_eq!(volume.read(&large, 0, &mut data), Err(Error::Disk));
}
