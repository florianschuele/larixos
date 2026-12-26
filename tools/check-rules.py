#!/usr/bin/env python3
# Copyright 2026 Florian Schuele
# SPDX-License-Identifier: Apache-2.0
"""Checks the rules for the source code that no compiler checks. They come from
the design decisions D3 (languages), D4 (CPU and portability) and D22 (scripts).

usage: check-rules.py
"""

import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
HEADER_LINES = 4


def git(*arguments):
    result = subprocess.run(
        ["git", *arguments], cwd=ROOT, capture_output=True, text=True, check=False
    )
    return result.stdout.splitlines()


def files(*patterns):
    """All files that are in the repository or would be added to it, and that
    match one of the patterns of git."""
    listed = git("ls-files", "--cached", "--others", "--exclude-standard", "--", *patterns)
    return [file for file in listed if (ROOT / file).is_file()]


def search(pattern, *patterns):
    """The lines in these files that match a pattern."""
    return git("grep", "--untracked", "-nE", pattern, "--", *patterns)


def without(file, text):
    """Whether no line of a file is exactly this text."""
    lines = (ROOT / file).read_text(encoding="utf-8", errors="replace").splitlines()
    return text not in lines


def without_header(file):
    """Whether a file does not start with a copyright and an SPDX line."""
    with open(ROOT / file, encoding="utf-8", errors="replace") as source:
        head = [source.readline() for _ in range(HEADER_LINES)]
    has_copyright = any(
        "Copyright " in line and line.split("Copyright ", 1)[1][:1].isdigit() for line in head
    )
    has_licence = any("SPDX-License-Identifier: Apache-2.0" in line for line in head)
    return not (has_copyright and has_licence)


def not_python(file):
    """Why a file is no valid Python, or nothing."""
    try:
        compile((ROOT / file).read_bytes(), file, "exec")
    except SyntaxError as error:
        return f"{file}:{error.lineno}: {error.msg}"
    return None


def broken_rules():
    """Returns each broken rule with the places that break it."""
    third_party = (ROOT / "third_party" / "README.md").read_text(encoding="utf-8")
    third_party_folders = sorted(
        {"/".join(file.split("/")[:2]) for file in files("third_party/*/*")}
    )
    no_header = (":!*.md", ":!*.png", ":!LICENSE", ":!NOTICE", ":!Cargo.lock", ":!.gitignore")
    rules = [
        (
            "assembly files belong in kernel/arch/",
            files("*.S", "*.s", "*.asm", ":!kernel/arch/", ":!third_party/"),
        ),
        (
            "inline assembly belongs in kernel/arch/",
            search(
                r"\b(__asm__|__asm|asm)\b",
                "*.c", "*.h", ":!kernel/arch/", ":!tests/", ":!third_party/",
            ),
        ),
        (
            "common kernel code reaches the CPU only through arch.h",
            search("#include.*arch/|__x86_64|__amd64", "kernel/*.c", "kernel/*.h", ":!kernel/arch/"),
        ),
        (
            "C code belongs in kernel/, its tests in tests/, header files of the C library in"
            " lib/c/include/, and nothing but lib/c/variadic.c beside them",
            files(
                "*.c", "*.h", ":!kernel/", ":!tests/", ":!third_party/", ":!lib/c/include/",
                ":!lib/c/variadic.c",
            ),
        ),
        ("Rust code belongs outside the kernel", files("kernel/*.rs")),
        (
            "Rust programs forbid unsafe code, which belongs in lib/",
            [
                file
                for file in files("*main.rs", ":!lib/")
                if without(file, "#![forbid(unsafe_code)]")
            ],
        ),
        (
            "third-party code must be listed in third_party/README.md",
            [folder for folder in third_party_folders if folder not in third_party],
        ),
        (
            "source files start with a copyright and an SPDX line",
            [file for file in files(*no_header, ":!third_party/") if without_header(file)],
        ),
        (
            "scripts are written in Python",
            files("*.sh", "*.awk", ":!third_party/"),
        ),
        (
            "Python files have no syntax errors",
            [error for error in map(not_python, files("*.py", "larix")) if error],
        ),
    ]
    return [(rule, places) for rule, places in rules if places]


def main():
    broken = broken_rules()
    for rule, places in broken:
        print(f"broken rule: {rule}", file=sys.stderr)
        for place in places:
            print(f"    {place}", file=sys.stderr)
    if broken:
        return 1
    print("source rules: passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
