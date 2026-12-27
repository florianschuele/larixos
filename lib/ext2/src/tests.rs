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
    // The tool adds the name only, without counting it.
    commands += "ln /notes/medium /second-name\nsif /notes/medium links_count 2\n";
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

fn check_creating(block_size: usize) {
    let mut volume = Volume::open(image(block_size)).unwrap();
    let mut root = volume.find("/").unwrap().unwrap();
    let mut many = volume.find("/many").unwrap().unwrap();
    let blocks_of_many = many.size;

    // A new file, in a directory that has room and in one that has to grow.
    let mut new = volume.create(&mut root, b"new").unwrap();
    assert!(new.is_file() && new.size == 0);
    assert_eq!(volume.find("/new").unwrap(), Some(new));
    assert_eq!(checked(&volume, "/new"), b"");
    volume.write(&mut new, 0, &content(50_000, 6)).unwrap();
    for i in 0..200 {
        let name = format!("another-file-with-a-long-name-{i}");
        let mut file = volume.create(&mut many, name.as_bytes()).unwrap();
        volume.write(&mut file, 0, name.as_bytes()).unwrap();
    }
    assert!(many.size > blocks_of_many);
    assert_eq!(volume.find("/many").unwrap(), Some(many));
    assert_eq!(checked(&volume, "/new"), content(50_000, 6));
    assert_eq!(
        checked(&volume, "/many/another-file-with-a-long-name-199"),
        b"another-file-with-a-long-name-199"
    );
    assert_eq!(
        read_all(&mut volume, "/many/another-file-with-a-long-name-0"),
        b"another-file-with-a-long-name-0"
    );

    // Names that cannot be created.
    assert_eq!(volume.create(&mut root, b"new").err(), Some(Error::Exists));
    assert_eq!(
        volume.create(&mut root, b"notes").err(),
        Some(Error::Exists)
    );
    assert_eq!(volume.create(&mut root, b"").err(), Some(Error::BadName));
    assert_eq!(volume.create(&mut root, b"a/b").err(), Some(Error::BadName));
    assert_eq!(
        volume.create(&mut root, b"a\0b").err(),
        Some(Error::BadName)
    );
    assert_eq!(
        volume.create(&mut root, &[b'x'; 256]).err(),
        Some(Error::BadName)
    );
    assert!(volume.create(&mut root, &[b'x'; 255]).is_ok());
    assert_eq!(
        volume.create(&mut new, b"x").err(),
        Some(Error::NotADirectory)
    );

    // Names that cannot be removed.
    assert_eq!(volume.remove(&root, b"missing"), Err(Error::Missing));
    assert_eq!(volume.remove(&root, b"notes"), Err(Error::NotAFile));
    assert_eq!(volume.remove(&new, b"x"), Err(Error::NotADirectory));

    // A file with two names loses one of them and keeps its content.
    volume.remove(&root, b"second-name").unwrap();
    assert_eq!(volume.find("/second-name").unwrap(), None);
    assert_eq!(checked(&volume, "/notes/medium"), content(100_000, 1));

    // The first and the last entries of blocks, and entries in between.
    for i in (0..300).filter(|i| *i != 7).step_by(3) {
        let name = format!("file-with-a-long-name-{i}");
        volume.remove(&many, name.as_bytes()).unwrap();
    }
    for i in 0..200 {
        let name = format!("another-file-with-a-long-name-{i}");
        volume.remove(&many, name.as_bytes()).unwrap();
    }
    assert_eq!(volume.find("/many/file-with-a-long-name-0").unwrap(), None);
    assert_eq!(
        checked(&volume, "/many/file-with-a-long-name-1"),
        b"Hello from a file.\n"
    );

    // The room of a large file can be used again, several times.
    let old = volume.find("/notes/old").unwrap().unwrap();
    volume.remove(&old, b"large").unwrap();
    assert_eq!(volume.find("/notes/old/large").unwrap(), None);
    for round in 0..4 {
        let mut large = volume.create(&mut root, b"large").unwrap();
        volume.write(&mut large, 0, &content(LARGE, round)).unwrap();
        assert_eq!(checked(&volume, "/large"), content(LARGE, round));
        volume.remove(&root, b"large").unwrap();
    }
    checked(&volume, "/new");

    // Until no inode is left.
    let result = (0..).find_map(|i| {
        let name = format!("{i}");
        volume.create(&mut root, name.as_bytes()).err()
    });
    assert_eq!(result, Some(Error::Full));
    assert_eq!(checked(&volume, "/new"), content(50_000, 6));
}

fn check_directories(block_size: usize) {
    let mut volume = Volume::open(image(block_size)).unwrap();
    let mut root = volume.find("/").unwrap().unwrap();

    // Directories in directories, with files in them.
    let mut first = volume.create_directory(&mut root, b"first").unwrap();
    assert!(first.is_directory());
    assert_eq!(volume.find("/first/./../first").unwrap(), Some(first));
    let mut second = volume.create_directory(&mut first, b"second").unwrap();
    assert_eq!(volume.find("/first").unwrap(), Some(first));
    assert_eq!(volume.find("/first/second/..").unwrap(), Some(first));
    let mut file = volume.create(&mut second, b"file").unwrap();
    volume.write(&mut file, 0, &content(30_000, 7)).unwrap();
    assert_eq!(checked(&volume, "/first/second/file"), content(30_000, 7));

    // A directory that grows and shrinks.
    for i in 0..300 {
        let name = format!("directory-with-a-long-name-{i}");
        volume
            .create_directory(&mut second, name.as_bytes())
            .unwrap();
    }
    checked(&volume, "/first/second/file");
    for i in 0..300 {
        let name = format!("directory-with-a-long-name-{i}");
        volume
            .remove_directory(&mut second, name.as_bytes())
            .unwrap();
    }
    assert_eq!(volume.find("/first/second").unwrap(), Some(second));

    // What cannot be created or removed.
    assert_eq!(
        volume.create_directory(&mut root, b"first").err(),
        Some(Error::Exists)
    );
    assert_eq!(
        volume.create_directory(&mut root, b"..").err(),
        Some(Error::BadName)
    );
    assert_eq!(
        volume.create_directory(&mut file, b"x").err(),
        Some(Error::NotADirectory)
    );
    assert_eq!(
        volume.remove_directory(&mut root, b"first"),
        Err(Error::NotEmpty)
    );
    assert_eq!(
        volume.remove_directory(&mut first, b"second"),
        Err(Error::NotEmpty)
    );
    assert_eq!(
        volume.remove_directory(&mut root, b"missing"),
        Err(Error::Missing)
    );
    assert_eq!(
        volume.remove_directory(&mut root, b"hello.txt"),
        Err(Error::NotADirectory)
    );
    assert_eq!(
        volume.remove_directory(&mut first, b"."),
        Err(Error::BadName)
    );
    assert_eq!(volume.remove(&first, b"second"), Err(Error::NotAFile));
    checked(&volume, "/first/second/file");

    // From the inside to the outside, everything goes again.
    volume.remove(&second, b"file").unwrap();
    volume.remove_directory(&mut first, b"second").unwrap();
    volume.remove_directory(&mut root, b"first").unwrap();
    assert_eq!(volume.find("/first").unwrap(), None);
    assert_eq!(volume.find("/").unwrap(), Some(root));

    // A directory that the tools have filled, after it is empty.
    let mut many = volume.find("/many").unwrap().unwrap();
    for i in (0..300).filter(|i| *i != 7) {
        let name = format!("file-with-a-long-name-{i}");
        volume.remove(&many, name.as_bytes()).unwrap();
    }
    volume.create_directory(&mut many, b"inner").unwrap();
    volume.remove_directory(&mut many, b"inner").unwrap();
    volume.remove_directory(&mut root, b"many").unwrap();
    assert_eq!(checked(&volume, "/hello.txt"), b"Hello from a file.\n");
}

fn check_renaming(block_size: usize) {
    let mut volume = Volume::open(image(block_size)).unwrap();
    let root = volume.find("/").unwrap().unwrap().number();
    let notes = volume.find("/notes").unwrap().unwrap().number();
    let old = volume.find("/notes/old").unwrap().unwrap().number();
    let many = volume.find("/many").unwrap().unwrap().number();

    // A file: in its directory, into a full one, and back to the top.
    volume
        .rename(root, b"hello.txt", root, b"greeting")
        .unwrap();
    assert_eq!(volume.find("/hello.txt").unwrap(), None);
    assert_eq!(read_all(&mut volume, "/greeting"), b"Hello from a file.\n");
    volume
        .rename(root, b"greeting", many, b"a-name-that-is-new")
        .unwrap();
    assert_eq!(
        checked(&volume, "/many/a-name-that-is-new"),
        b"Hello from a file.\n"
    );
    volume
        .rename(many, b"a-name-that-is-new", root, b"hello.txt")
        .unwrap();

    // What cannot work changes nothing.
    assert_eq!(
        volume.rename(root, b"missing", root, b"x"),
        Err(Error::Missing)
    );
    assert_eq!(
        volume.rename(root, b"hello.txt", root, b"empty"),
        Err(Error::Exists)
    );
    assert_eq!(
        volume.rename(root, b"hello.txt", root, b"a/b"),
        Err(Error::BadName)
    );
    assert_eq!(
        volume.rename(root, b"notes", old, b"inside"),
        Err(Error::IntoItself)
    );
    assert_eq!(
        volume.rename(root, b"notes", notes, b"inside"),
        Err(Error::IntoItself)
    );
    assert_eq!(checked(&volume, "/hello.txt"), b"Hello from a file.\n");

    // A directory with content moves to another one and gets a new name there.
    volume.rename(notes, b"old", many, b"moved").unwrap();
    assert_eq!(volume.find("/notes/old").unwrap(), None);
    assert_eq!(
        volume.find("/many/moved/..").unwrap().unwrap().number(),
        many
    );
    assert_eq!(checked(&volume, "/many/moved/large"), content(LARGE, 2));
    // In its directory, and back to where it was.
    volume.rename(many, b"moved", many, b"again").unwrap();
    volume.rename(many, b"again", notes, b"old").unwrap();
    assert_eq!(
        volume.find("/notes/old/..").unwrap().unwrap().number(),
        notes
    );
    assert_eq!(checked(&volume, "/notes/old/large"), content(LARGE, 2));
}

#[test]
fn renaming_small_blocks() {
    check_renaming(1024);
}

#[test]
fn renaming_large_blocks() {
    check_renaming(4096);
}

#[test]
fn directories_small_blocks() {
    check_directories(1024);
}

#[test]
fn directories_large_blocks() {
    check_directories(4096);
}

#[test]
fn creating_small_blocks() {
    check_creating(1024);
}

#[test]
fn creating_large_blocks() {
    check_creating(4096);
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
