# D2: Kernel structure

**Date:** 2026-12-23
**Status:** accepted

## Question

Which parts of the system run inside the kernel, and which run as separate processes?

## Options considered

| Option | For | Against |
|---|---|---|
| **Monolithic**: drivers, files and network in the kernel | Few moving parts, fast | One bug can crash everything |
| **Microkernel**: only memory, scheduling and messages in the kernel | Strong isolation, clear boundaries | Needs working messaging before a disk can be read. Harder to debug early on |
| **Hybrid**: core services in the kernel, some drivers outside | The boundary can move over time | No clear rule for what belongs where |
| **Language-isolated**: one address space, with a small trusted core and safe code around it | Separation without the switching cost | Needs a kernel written almost entirely in a safe language |

## Decision

A microkernel. Something belongs inside only if it cannot work safely outside. Small size is a guiding principle, not a fixed number of lines: the size is reported by the automatic checks, and notable growth needs a reason.

## Why

- A monolithic kernel conflicts with restartable drivers ([D1](D01-design-goals.md)).
- A language-isolated kernel conflicts with a kernel written in C ([D3](D03-language.md)).
- Compared with a hybrid, a microkernel also isolates the file system and the network code. A bug there stops one service instead of the whole system.
- The rule for what belongs in the kernel is clear and can be checked.
- The C code stays small. File system and network code can be pure Rust programs.

## What this makes harder

- The path to a working shell is longer.
- Reading a file takes more messages: program, file service, driver.

## Reconsider if

- The kernel keeps growing because required functions do not work outside it.
- The extra messages for file access cost too much even with shared memory for large data.
