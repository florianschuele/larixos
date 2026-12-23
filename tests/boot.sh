#!/bin/sh
# Copyright 2026 Florian Schuele
# SPDX-License-Identifier: Apache-2.0
#
# Boots the image in QEMU without a window and checks the messages of the
# kernel on the serial port. A crash ends QEMU, a hang ends at the time limit.

set -eu

if [ $# -lt 1 ]; then
    echo "usage: $0 QEMU [QEMU_OPTION...]" >&2
    exit 2
fi

# The virtual machine has 256 MiB. Most of it must be free.
expected='Larix kernel started
Screen: [0-9]* x [0-9]* pixels
2[0-9][0-9] MiB free'
last='Nothing left to do, halting'
gave_up='Larix cannot start'

dir=$(mktemp -d)
qemu=
trap 'if [ -n "$qemu" ]; then kill "$qemu" 2>/dev/null || true; fi; rm -rf "$dir"' EXIT
trap 'exit 1' INT TERM

# -snapshot discards everything that is written to the disk or the firmware
# settings.
: >"$dir/serial.log"
"$@" -snapshot -display none -serial "file:$dir/serial.log" 2>"$dir/qemu.log" &
qemu=$!

tries=$((${BOOT_TIMEOUT:-60} * 5))
while [ $tries -gt 0 ] && kill -0 "$qemu" 2>/dev/null &&
    ! grep -q -e "$last" -e "$gave_up" "$dir/serial.log"; do
    sleep 0.2
    tries=$((tries - 1))
done

failed=0
while read -r line; do
    if ! grep -q "$line" "$dir/serial.log"; then
        echo "boot test: missing message: $line" >&2
        failed=1
    fi
done <<END
$expected
$last
END

if [ $failed -ne 0 ]; then
    echo "boot test: FAILED" >&2
    cat -v "$dir/qemu.log" "$dir/serial.log" >&2
    exit 1
fi
echo "boot test: passed"
