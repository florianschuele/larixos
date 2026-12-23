#!/bin/sh
# Copyright 2026 Florian Schuele
# SPDX-License-Identifier: Apache-2.0
#
# Reports the size of the kernel. This is information only: there is no limit.

set -eu

if [ $# -ne 1 ]; then
    echo "usage: $0 KERNEL" >&2
    exit 2
fi

# Counts lines that contain more than white space and comments.
lines() {
    cat "$@" | awk '
        /^[[:space:]]*\/\*/ { comment = 1 }
        !comment && !/^[[:space:]]*(\/\/.*)?$/ { count++ }
        /\*\// { comment = 0 }
        END { print count + 0 }'
}

common=$(find kernel -path kernel/arch -prune -o -name '*.[ch]' -print)
arch=$(find kernel/arch -name '*.[chS]')

# File names in the kernel contain no spaces, so the unquoted lists are safe.
{
    printf 'Kernel size\n'
    printf '  common code         %7d lines\n' "$(lines $common)"
    printf '  CPU-specific code   %7d lines\n' "$(lines $arch)"
    set -- $(llvm-size "$1" | tail -n 1)
    printf '  code and constants  %7d bytes\n' "$1"
    printf '  data                %7d bytes\n' $(($2 + $3))
}
