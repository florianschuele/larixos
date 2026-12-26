#!/usr/bin/env python3
# Copyright 2026 Florian Schuele
# SPDX-License-Identifier: Apache-2.0
"""Runs the static analysis for C files, with the flags of the build.

usage: lint.py BUILD_DIRECTORY FILE...

One run of clang-tidy for each file: version 18 reports errors that do not exist
if it checks several files at once. The runs go on side by side.

Some files of the kernel are also compiled for unit tests, with other flags. The
analysis uses the flags for the kernel.
"""

import json
import os
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

KERNEL_TARGET = "--target=x86_64-unknown-none-elf"


def kernel_commands(build, directory):
    """Writes a list of compiler commands that has only those for the kernel."""
    text = (Path(build) / "compile_commands.json").read_text(encoding="utf-8")
    commands = [entry for entry in json.loads(text) if KERNEL_TARGET in entry["command"]]
    target = Path(directory) / "compile_commands.json"
    target.write_text(json.dumps(commands), encoding="utf-8")


def main():
    if len(sys.argv) < 3:
        print(f"usage: {sys.argv[0]} BUILD_DIRECTORY FILE...", file=sys.stderr)
        return 2
    with tempfile.TemporaryDirectory() as build:
        kernel_commands(sys.argv[1], build)
        return run(build, sys.argv[2:])


def run(build, files):
    def check(file):
        return subprocess.run(
            ["clang-tidy", "--quiet", "-p", build, file],
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
            check=False,
        )

    failed = False
    with ThreadPoolExecutor(max_workers=os.cpu_count()) as pool:
        for result in pool.map(check, files):
            if result.returncode != 0:
                print(result.stdout, end="")
                failed = True
    if failed:
        return 1
    print("static analysis: passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
