#!/usr/bin/env python3
# Copyright 2026 Florian Schuele
# SPDX-License-Identifier: Apache-2.0
"""Adds the function and the source line to the stack trace of a crash report.

usage: name-addresses.py KERNEL < REPORT
"""

import subprocess
import sys

KERNEL_ADDRESSES = "ffffffff"


def address_of(line):
    """Returns the address that a line of a stack trace names, or None."""
    if line.startswith("  at   " + KERNEL_ADDRESSES):
        return int(line.rsplit(" ", 1)[1], 16)
    if line.startswith("  from " + KERNEL_ADDRESSES):
        # The address to return to is behind the call, which can already be the
        # next function. One byte earlier is still inside the call.
        return int(line.rsplit(" ", 1)[1], 16) - 1
    return None


def name_addresses(kernel, report):
    """Returns the lines of a report, with a name behind each address."""
    lines = report.replace("\r", "").splitlines()
    addresses = {}
    for number, line in enumerate(lines):
        try:
            address = address_of(line)
        except ValueError:
            address = None
        if address is not None:
            addresses[number] = address
    if addresses:
        # One process names all addresses. It prints one line for each of them.
        command = ["llvm-addr2line", "-psfe", kernel]
        command += [f"{address:#x}" for address in addresses.values()]
        result = subprocess.run(command, capture_output=True, text=True, check=False)
        names = result.stdout.splitlines()
        if result.returncode == 0 and len(names) == len(addresses):
            for number, name in zip(addresses, names):
                lines[number] += "  " + name
    return lines


def main():
    if len(sys.argv) != 2:
        print(f"usage: {sys.argv[0]} KERNEL < REPORT", file=sys.stderr)
        return 2
    # A report can contain any bytes. They come out as they went in.
    report = sys.stdin.buffer.read().decode("utf-8", errors="surrogateescape")
    for line in name_addresses(sys.argv[1], report):
        sys.stdout.buffer.write(line.encode("utf-8", errors="surrogateescape") + b"\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
