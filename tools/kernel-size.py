#!/usr/bin/env python3
# Copyright 2026 Florian Schuele
# SPDX-License-Identifier: Apache-2.0
"""Reports the size of the kernel. This is information only: there is no limit.

usage: kernel-size.py KERNEL
"""

import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def lines(files):
    """Counts the lines that contain more than white space and comments."""
    count = 0
    for file in files:
        comment = False
        for line in file.read_text(encoding="utf-8").splitlines():
            if re.match(r"\s*/\*", line):
                comment = True
            if not comment and not re.fullmatch(r"\s*(//.*)?", line):
                count += 1
            if "*/" in line:
                comment = False
    return count


def main():
    if len(sys.argv) != 2:
        print(f"usage: {sys.argv[0]} KERNEL", file=sys.stderr)
        return 2
    kernel = ROOT / "kernel"
    arch = [file for file in (kernel / "arch").rglob("*") if file.suffix in (".c", ".h", ".S")]
    common = [
        file
        for file in kernel.rglob("*")
        if file.suffix in (".c", ".h") and kernel / "arch" not in file.parents
    ]
    sizes = subprocess.run(["llvm-size", sys.argv[1]], capture_output=True, text=True, check=True)
    text, data, bss = (int(number) for number in sizes.stdout.splitlines()[-1].split()[:3])
    print("Kernel size")
    print(f"  common code         {lines(common):7d} lines")
    print(f"  CPU-specific code   {lines(arch):7d} lines")
    print(f"  code and constants  {text:7d} bytes")
    print(f"  data                {data + bss:7d} bytes")
    return 0


if __name__ == "__main__":
    sys.exit(main())
