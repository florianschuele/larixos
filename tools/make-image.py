#!/usr/bin/env python3
# Copyright 2026 Florian Schuele
# SPDX-License-Identifier: Apache-2.0
"""Creates a bootable disk image: a GPT disk with one FAT32 partition, the EFI
system partition. UEFI firmware reads it and starts EFI/BOOT/BOOTX64.EFI.

usage: make-image.py IMAGE KERNEL LIMINE_EFI LIMINE_CONF [PROGRAM...]

The tools write directly into the image file, so no root rights are needed.
"""

import os
import subprocess
import sys
from pathlib import Path

SECTOR = 512
# In sectors. The partition starts at 1 MiB and leaves 1 MiB free at the end,
# where GPT keeps a second copy of the partition table.
DISK = 131072
START = 2048
SIZE = DISK - 2 * START

# sfdisk is outside the search path of normal users on some systems.
ENVIRONMENT = dict(os.environ, PATH=os.environ.get("PATH", "") + ":/usr/sbin:/sbin")


def run(*command, text=None):
    subprocess.run(
        [str(part) for part in command], input=text, text=True, check=True, env=ENVIRONMENT
    )


def main():
    if len(sys.argv) < 5:
        usage = "IMAGE KERNEL LIMINE_EFI LIMINE_CONF [PROGRAM...]"
        print(f"usage: {sys.argv[0]} {usage}", file=sys.stderr)
        return 2
    image, kernel, limine_efi, limine_conf = (Path(path) for path in sys.argv[1:5])
    programs = [Path(path) for path in sys.argv[5:]]

    image.unlink(missing_ok=True)
    with open(image, "wb") as file:
        file.truncate(DISK * SECTOR)
    run("sfdisk", "--quiet", image, text=f"label: gpt\nstart={START}, size={SIZE}, type=uefi\n")

    # mtools addresses a partition inside an image as FILE@@OFFSET.
    partition = f"{image}@@{START * SECTOR}"
    run("mformat", "-i", partition, "-F", "-c", 1, "-T", SIZE, "-H", START, "-v", "LARIXOS", "::")
    run("mmd", "-i", partition, "::/EFI", "::/EFI/BOOT", "::/programs")
    run("mcopy", "-i", partition, limine_efi, "::/EFI/BOOT/BOOTX64.EFI")
    run("mcopy", "-i", partition, kernel, "::/larix.elf")

    # The boot loader loads every program that its settings list.
    settings = limine_conf.read_text(encoding="utf-8")
    for program in programs:
        settings += f"    module_path: boot():/programs/{program.name}\n"
    run("mcopy", "-i", partition, "-", "::/EFI/BOOT/limine.conf", text=settings)
    for program in programs:
        run("mcopy", "-i", partition, program, "::/programs/")
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except subprocess.CalledProcessError as error:
        print(f"make-image.py: {error}", file=sys.stderr)
        sys.exit(1)
