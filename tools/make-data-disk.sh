#!/bin/sh
# Copyright 2026 Florian Schuele
# SPDX-License-Identifier: Apache-2.0
#
# Creates the second disk of the virtual machine: 16 MiB in the ext2 format, with a
# few files and directories. The test program "reader" expects exactly this content.
# The programs that are named after the image go into the directory /bin.

set -eu

if [ $# -lt 1 ]; then
    echo "usage: $0 IMAGE [PROGRAM...]" >&2
    exit 2
fi
image=$1
shift

# The tools are outside the search path of normal users on some systems.
PATH=$PATH:/usr/sbin:/sbin

dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT

printf 'Hello from a file.\n' >"$dir/hello"
# 100000 letters: byte number i is the letter number i % 26.
awk 'BEGIN { for (i = 0; i < 100000; i++) printf "%c", 97 + i % 26 }' >"$dir/medium"
{
    echo "mkdir /notes"
    echo "mkdir /many"
    echo "write $dir/hello /hello.txt"
    echo "write $dir/medium /notes/medium"
    echo "mkdir /bin"
    for program in "$@"; do
        echo "write $program /bin/$(basename "$program")"
    done
    for i in $(seq 1 40); do
        echo "write $dir/hello /many/file-$i"
    done
} >"$dir/commands"

rm -f "$image"
mke2fs -q -t ext2 -b 1024 -F "$image" 16M
debugfs -w -f "$dir/commands" "$image" >/dev/null 2>&1
