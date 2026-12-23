#!/bin/sh
# Copyright 2026 Florian Schuele
# SPDX-License-Identifier: Apache-2.0
#
# Adds the function and the source line to the stack trace of a crash report.
#
# usage: name-addresses.sh KERNEL < REPORT

set -eu

if [ $# -ne 1 ]; then
    echo "usage: $0 KERNEL < REPORT" >&2
    exit 2
fi

tr -d '\r' | while IFS= read -r line; do
    case $line in
    "  at   ffffffff"*)
        line="$line  $(llvm-addr2line -psfe "$1" "0x${line##* }")"
        ;;
    "  from ffffffff"*)
        # The address to return to is behind the call, which can already be the
        # next function. One byte earlier is still inside the call.
        # The shell cannot calculate with the full 64 bits.
        low=$(printf '%08x' $((0x${line##* ffffffff} - 1)))
        line="$line  $(llvm-addr2line -psfe "$1" "0xffffffff$low")"
        ;;
    esac
    printf '%s\n' "$line"
done
