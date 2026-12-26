# D22: Build system and scripts

**Date:** 2026-12-26
**Status:** accepted

## Question

The build is one `Makefile`, and the tests and tools around it are shell and awk scripts. Both have grown with every phase. What builds LarixOS, and in which language are the scripts written?

## Options considered

**Build system**

| Option | For | Against |
|---|---|---|
| **Stay with make** | One file, on every system, short commands | Every disk image is a copied rule. No list of compiler commands for other tools. Dependencies on flags and headers are written by hand |
| **CMake with Ninja** | Functions in place of copied rules. Writes the compiler commands for clangd and clang-tidy. Tracks flags and headers itself. Tests can run in parallel, and single tests alone | Longer commands. One more language to read |
| **west on top of CMake** | Short commands of our own. Pins the code of other projects to exact versions | It manages many repositories, and there is one. The repository works only inside a workspace, and west is installed with `pip` |

**Language of scripts**

| Option | For | Against |
|---|---|---|
| **Stay with shell and awk** | On every system. Short for scripts that only call other tools | No numbers with 64 bits. Processes, pipes and time limits are handled by hand |
| **Python** | Processes, time limits, large numbers and text in its standard library. On every development system and in the workflow without an install | One more language. Its patterns differ from those of `grep` |
| **Rust** | No new language, as for the tool of D20 | Much code for a script that mostly starts other programs, and it has to be compiled first |

## Decision

1. CMake with Ninja builds LarixOS. Cargo still builds the Rust programs, and CMake calls it.
2. Scripts are written in Python, with its standard library only.
3. west is not used.

The move happens in this order:

- The scripts that run the tests in QEMU move to Python first, under the existing `Makefile`.
- Then CMake is added next to the `Makefile`, and replaces it once it builds the same kernel and runs the same checks.
- The other shell and awk scripts move after that. Until then they stay as they are, but no new one is added.

Addition (2026-12-26): the script `larix` in the top folder gives the long commands short names, such as `./larix run` and `./larix check`. It shows the command of CMake or CTest that it runs.

## Why

- About 20 disk images and 15 test kernels differ only in their names and their lists of programs. A function describes each of them in one line.
- The list of compiler commands lets the editor and the static analysis use the exact flags of the build, without a second copy of them.
- The tests that measure times need the machine for themselves, all others do not. CMake can express this, so that the checks can run in parallel.
- The script that runs a test starts QEMU, types keys, waits with a time limit and calculates with kernel addresses. This is the kind of work where shell is at its limit.
- Python needs nothing installed, so the list of tools does not grow. With the standard library only, there are no versions of packages to follow.
- The rule of D3 stays as it is: C in the kernel, Rust outside of it. Python and CMake only run on the computer that builds LarixOS.

## What this makes harder

- Commands get longer: `make run` becomes `cmake --build build --target run`.
- The files in `tests/expected/` hold patterns for `grep`. Python reads some characters in another way, so every file has to be checked when the test runner moves.
- Cargo no longer shares the number of parallel jobs with the rest of the build.
- Nothing checks the Python code yet, as the compiler warnings and the static analysis do for C and Rust.
- For a while there are scripts in three languages.

## Reconsider if

- Whole source trees of other projects become part of the build, each with its own repository and our changes on top, such as a ported C library (D13). Then west, or another tool that pins repositories, earns its place.
- The long commands stay a nuisance. Then a small script in the repository can provide `run`, `check` and `debug` as short commands.
- The scripts need packages from outside the standard library. That adds an install step, and is a decision of its own.
