#!/bin/sh
# Copyright 2026 Florian Schuele
# SPDX-License-Identifier: Apache-2.0
#
# Creates a bootable disk image: a GPT disk with one FAT32 partition, the EFI
# system partition. UEFI firmware reads it and starts EFI/BOOT/BOOTX64.EFI.
#
# The tools write directly into the image file, so no root rights are needed.

set -eu

if [ $# -lt 4 ]; then
    echo "usage: $0 IMAGE KERNEL LIMINE_EFI LIMINE_CONF [PROGRAM...]" >&2
    exit 2
fi
image=$1 kernel=$2 limine_efi=$3 limine_conf=$4
shift 4

# sfdisk is outside the search path of normal users on some systems.
PATH=$PATH:/usr/sbin:/sbin

# In sectors of 512 bytes. The partition starts at 1 MiB and leaves 1 MiB free
# at the end, where GPT keeps a second copy of the partition table.
disk=131072
start=2048
size=$((disk - 2 * start))

rm -f "$image"
truncate -s $((disk * 512)) "$image"
printf 'label: gpt\nstart=%d, size=%d, type=uefi\n' "$start" "$size" |
    sfdisk --quiet "$image"

# mtools addresses a partition inside an image as FILE@@OFFSET.
partition=$image@@$((start * 512))
mformat -i "$partition" -F -c 1 -T "$size" -H "$start" -v LARIXOS ::
mmd -i "$partition" ::/EFI ::/EFI/BOOT ::/programs
mcopy -i "$partition" "$limine_efi" ::/EFI/BOOT/BOOTX64.EFI
mcopy -i "$partition" "$kernel" ::/larix.elf

# The boot loader loads every program that its settings list.
{
    cat "$limine_conf"
    for program in "$@"; do
        echo "    module_path: boot():/programs/$(basename "$program")"
    done
} | mcopy -i "$partition" - ::/EFI/BOOT/limine.conf
for program in "$@"; do
    mcopy -i "$partition" "$program" ::/programs/
done
