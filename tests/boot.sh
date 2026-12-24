#!/bin/sh
# Copyright 2026 Florian Schuele
# SPDX-License-Identifier: Apache-2.0
#
# Boots an image in QEMU without a window and checks the messages of the kernel
# on the serial port. A file in tests/expected/ lists them, one pattern per
# line. The last one ends the test. A restart ends QEMU, a hang ends at the time
# limit.
#
# A line that starts with "!" is a pattern for a message that must not appear.
#
# A line such as "# Keys: shift-a b ret" lists keys to press once the keyboard
# driver is ready. A line "# Keys after: PATTERN" names another message to wait for. The names are those of the "sendkey" command of QEMU.

set -eu

if [ $# -lt 3 ]; then
    echo "usage: $0 EXPECTED KERNEL QEMU [QEMU_OPTION...]" >&2
    exit 2
fi
expected=$1
kernel=$2
shift 2
name="$(basename "$expected") test"

dir=$(mktemp -d)
qemu=
trap 'if [ -n "$qemu" ]; then kill "$qemu" 2>/dev/null || true; fi; rm -rf "$dir"' EXIT
trap 'exit 1' INT TERM

grep -v '^[#!]' "$expected" >"$dir/patterns"
sed -n 's/^!//p' "$expected" >"$dir/forbidden"
last=$(tail -n 1 "$dir/patterns")
keys=$(sed -n 's/^# Keys: //p' "$expected")
keys_after=$(sed -n 's/^# Keys after: //p' "$expected")

: >"$dir/serial.log"
mkfifo "$dir/monitor"
exec 3<>"$dir/monitor" # Reading and writing, so that neither side has to wait.
"$@" -display none -serial "file:$dir/serial.log" -monitor stdio \
    <"$dir/monitor" >/dev/null 2>"$dir/qemu.log" &
qemu=$!

# After any of these messages, the kernel stops.
end='Larix cannot start|The system is halted|Another crash'
tries=$((${BOOT_TIMEOUT:-180} * 5))
while [ $tries -gt 0 ] && kill -0 "$qemu" 2>/dev/null &&
    ! grep -qE "$last|$end" "$dir/serial.log"; do
    if [ -n "$keys" ] && grep -q "${keys_after:-^keyboard: ready}" "$dir/serial.log"; then
        for key in $keys; do
            echo "sendkey $key" >&3
        done
        keys=
    fi
    sleep 0.2
    tries=$((tries - 1))
done

tools/name-addresses.sh "$kernel" <"$dir/serial.log" >"$dir/named.log"

failed=0
while read -r pattern; do
    if ! grep -q "$pattern" "$dir/named.log"; then
        echo "$name: missing message: $pattern" >&2
        failed=1
    fi
done <"$dir/patterns"
while read -r pattern; do
    if grep -q "$pattern" "$dir/named.log"; then
        echo "$name: message that must not appear: $pattern" >&2
        failed=1
    fi
done <"$dir/forbidden"

# Tests print these when something happens that must not happen.
if grep -E 'NOT STOPPED|WRONG RESULT|WOKE UP' "$dir/named.log" >&2; then
    failed=1
fi

if [ $failed -ne 0 ]; then
    echo "$name: FAILED" >&2
    cat -v "$dir/qemu.log" "$dir/named.log" >&2
    exit 1
fi
echo "$name: passed"

# Measurements are part of the result.
grep -E "^(speed|blocked): .* ns" "$dir/named.log" || true
