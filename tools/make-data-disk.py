#!/usr/bin/env python3
# Copyright 2026 Florian Schuele
# SPDX-License-Identifier: Apache-2.0
"""Creates the second disk of the virtual machine: 16 MiB in the ext2 format,
with a few files and directories.

usage: make-data-disk.py IMAGE [PROGRAM...]

The test program "reader" expects exactly this content. The programs that are
named after the image go into the directory /bin, and the commands for the test of
the shell into /scripts.
"""

import os
import subprocess
import sys
import tempfile
from pathlib import Path

SCRIPT = Path(__file__).resolve().parent.parent / "tests" / "script"
HELLO = "Hello from a file.\n"
# 100000 letters: byte number i is the letter number i % 26.
MEDIUM = "".join(chr(ord("a") + i % 26) for i in range(100000))
MANY = 40

# The tools are outside the search path of normal users on some systems.
ENVIRONMENT = dict(os.environ, PATH=os.environ.get("PATH", "") + ":/usr/sbin:/sbin")


def main():
    if len(sys.argv) < 2:
        print(f"usage: {sys.argv[0]} IMAGE [PROGRAM...]", file=sys.stderr)
        return 2
    image = Path(sys.argv[1])
    programs = [Path(path) for path in sys.argv[2:]]

    with tempfile.TemporaryDirectory() as directory:
        hello = Path(directory) / "hello"
        medium = Path(directory) / "medium"
        hello.write_text(HELLO, encoding="ascii")
        medium.write_text(MEDIUM, encoding="ascii")
        commands = [
            "mkdir /notes",
            "mkdir /many",
            f"write {hello} /hello.txt",
            f"write {medium} /notes/medium",
            "mkdir /bin",
            "mkdir /scripts",
            f"write {SCRIPT} /scripts/test",
        ]
        commands += [f"write {program} /bin/{program.name}" for program in programs]
        commands += [f"write {hello} /many/file-{number}" for number in range(1, MANY + 1)]
        list_file = Path(directory) / "commands"
        list_file.write_text("".join(command + "\n" for command in commands), encoding="utf-8")

        image.unlink(missing_ok=True)
        subprocess.run(
            ["mke2fs", "-q", "-t", "ext2", "-b", "1024", "-F", image, "16M"],
            check=True,
            env=ENVIRONMENT,
        )
        subprocess.run(
            ["debugfs", "-w", "-f", list_file, image],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            check=True,
            env=ENVIRONMENT,
        )
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except subprocess.CalledProcessError as error:
        print(f"make-data-disk.py: {error}", file=sys.stderr)
        sys.exit(1)
