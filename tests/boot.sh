#!/bin/sh
# Copyright 2026 Florian Schuele
# SPDX-License-Identifier: Apache-2.0
#
# Boots the image in QEMU without a window and checks that the kernel starts,
# that Limine accepts the requested protocol revision, that the kernel reaches
# its end without a crash, and that its messages arrive on the serial port.

set -eu

if [ $# -lt 2 ]; then
    echo "usage: $0 KERNEL QEMU [QEMU_OPTION...]" >&2
    exit 2
fi
kernel=$1
shift

dir=$(mktemp -d)
qemu=
trap 'if [ -n "$qemu" ]; then kill "$qemu" 2>/dev/null || true; fi; rm -rf "$dir"' EXIT
trap 'exit 1' INT TERM

# -snapshot discards everything that is written to the disk or the firmware
# settings. The socket is private to this run, so a debugging session can stay
# open at the same time.
"$@" -snapshot -display none -serial "file:$dir/serial.log" -S -gdb "unix:$dir/gdb,server=on,wait=off" \
    2>"$dir/qemu.log" &
qemu=$!

tries=50
while [ ! -S "$dir/gdb" ] && [ $tries -gt 0 ]; do
    sleep 0.1
    tries=$((tries - 1))
done

if timeout "${BOOT_TIMEOUT:-60}" gdb -nx -batch -ex "target remote $dir/gdb" \
    -x tests/boot.gdb "$kernel" >"$dir/gdb.log" 2>&1 </dev/null &&
    grep -q '^BOOT PASSED$' "$dir/gdb.log" &&
    grep -q 'Larix kernel started' "$dir/serial.log"; then
    echo "boot test: passed"
else
    echo "boot test: FAILED" >&2
    for log in qemu gdb serial; do
        echo "--- $log ---"
        cat -v "$dir/$log.log"
    done >&2
    exit 1
fi
