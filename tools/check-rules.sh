#!/bin/sh
# Copyright 2026 Florian Schuele
# SPDX-License-Identifier: Apache-2.0
#
# Checks the rules for the source code that no compiler checks. They come from
# the design decisions D3 (languages) and D4 (CPU and portability).

set -eu
cd "$(dirname "$0")/.."

status=0

# rule TEXT VIOLATIONS: reports the violations, if there are any.
rule() {
    if [ -n "$2" ]; then
        echo "broken rule: $1" >&2
        echo "$2" | sed 's/^/    /' >&2
        status=1
    fi
}

# All files that are in the repository or would be added to it.
files() {
    git ls-files --cached --others --exclude-standard -- "$@" |
        while read -r file; do [ ! -f "$file" ] || echo "$file"; done
}

search() {
    pattern=$1
    shift
    git grep --untracked -nE "$pattern" -- "$@" || true
}

rule "assembly files belong in kernel/arch/" \
    "$(files '*.S' '*.s' '*.asm' ':!kernel/arch/' ':!third_party/')"

rule "inline assembly belongs in kernel/arch/" \
    "$(search '\b(__asm__|__asm|asm)\b' '*.c' '*.h' ':!kernel/arch/' ':!tests/' ':!third_party/')"

rule "common kernel code reaches the CPU only through arch.h" \
    "$(search '#include.*arch/|__x86_64|__amd64' 'kernel/*.c' 'kernel/*.h' ':!kernel/arch/')"

rule "C code belongs in kernel/, its tests in tests/" \
    "$(files '*.c' '*.h' ':!kernel/' ':!tests/' ':!third_party/')"

rule "Rust code belongs outside the kernel" \
    "$(files 'kernel/*.rs')"

rule "Rust programs forbid unsafe code, which belongs in lib/" \
    "$(files '*main.rs' ':!lib/' |
        while read -r file; do grep -q '^#!\[forbid(unsafe_code)\]' "$file" || echo "$file"; done)"

rule "third-party code must be listed in third_party/README.md" \
    "$(files 'third_party/*/*' | cut -d/ -f1-2 | sort -u |
        while read -r dir; do grep -qF "$dir" third_party/README.md || echo "$dir"; done)"

rule "source files start with a copyright and an SPDX line" \
    "$(files ':!*.md' ':!*.png' ':!LICENSE' ':!NOTICE' ':!Cargo.lock' ':!.gitignore' ':!third_party/' |
        while read -r file; do
            head -n 4 "$file" | grep -q 'Copyright [0-9]' &&
                head -n 4 "$file" | grep -q 'SPDX-License-Identifier: Apache-2.0' ||
                echo "$file"
        done)"

[ $status -ne 0 ] || echo "source rules: passed"
exit $status
