#!/usr/bin/env python3
# Copyright 2026 Florian Schuele
# SPDX-License-Identifier: Apache-2.0
"""Runs a test whose disk keeps what is written, and checks the disk afterwards
with a tool that we have not written.

usage: kept.py NAME EXPECTED[,EXPECTED...] KERNEL DISK SETTINGS QEMU [QEMU_OPTION...]

The machine boots once for each expected file, in their order, with the same
disk. The disk and the settings of the firmware are copies, because other tests
read the originals at the same time. The option "-snapshot", with which QEMU
forgets what is written, is left out.

QEMU does not wait until this computer has written the copy of the disk to its
own disk. Such a wait can take longer than a second, and the supervisor then
ends the file service, which does not answer in that time.
"""

import os
import shutil
import subprocess
import sys
from pathlib import Path

BOOT = Path(__file__).resolve().parent / "boot.py"


def main():
    if len(sys.argv) < 7:
        usage = "NAME EXPECTED[,EXPECTED...] KERNEL DISK SETTINGS QEMU [QEMU_OPTION...]"
        print(f"usage: {sys.argv[0]} {usage}", file=sys.stderr)
        return 2
    name, expected, kernel, disk, settings = sys.argv[1:6]
    build = Path(disk).parent
    disk_copy = build / f"{name}-data.img"
    settings_copy = build / f"{name}-vars.fd"
    shutil.copyfile(disk, disk_copy)
    shutil.copyfile(settings, settings_copy)
    qemu = []
    for option in sys.argv[6:]:
        if option == "-snapshot":
            continue
        if disk in option:
            option = option.replace(disk, str(disk_copy)) + ",cache=unsafe"
        qemu.append(option.replace(settings, str(settings_copy)))

    for file in expected.split(","):
        result = subprocess.run([sys.executable, BOOT, file, kernel] + qemu, check=False)
        if result.returncode != 0:
            return result.returncode

    # The tool is outside the search path of normal users on some systems.
    environment = dict(os.environ, PATH=os.environ.get("PATH", "") + ":/usr/sbin:/sbin")
    check = subprocess.run(
        ["e2fsck", "-f", "-n", disk_copy],
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
        check=False,
        env=environment,
    )
    (build / f"{name}-check.log").write_text(check.stdout, encoding="utf-8")
    if check.returncode != 0:
        print(f"{name} test: FAILED, the disk has errors")
        print(check.stdout, end="")
        return 1
    print(f"{name} test: passed, the disk has no errors")
    return 0


if __name__ == "__main__":
    sys.exit(main())
