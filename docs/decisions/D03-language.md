# D3: Languages

**Date:** 2026-12-23
**Status:** accepted

## Question

Which languages are used for the kernel, the drivers and the services, and where is the line between them?

## Options considered

**Language:** C, Rust, Zig and C++. Each also needs a small amount of assembly.

**Line between C and Rust:**

| Option | For | Against |
|---|---|---|
| **1. At the process boundary**: the kernel in C, all drivers and services in Rust | The languages never mix inside one program | The compiler does not check memory safety in the kernel, so the kernel must stay small |
| **2. Inside the kernel**: C for the lowest layer, Rust for the rest | More of the kernel is protected | Neither compiler checks the calls between C and Rust |
| **3. C nearly everywhere**, Rust for selected parts | Only one main language | Little protection |

## Decision

Option 1. The whole kernel is written in C, all drivers and services in Rust. They exchange only messages.

One exception (2026-12-26): the C library has one C file of our own, which takes the arguments of `printf` apart (D13).

## Why

- C maps directly to the machine, has mature tools and is used by most existing kernels and hardware documentation.
- Most of the system's code will be drivers and services, and that is where Rust's checks apply.
- With the line at the process boundary there are no unchecked calls between the two languages.
- As long as system calls and messages stay the same, the kernel could be replaced without rewriting drivers and services.
- Clang and Rust both build on LLVM, so one linker and one debugger can serve both.

## What this makes harder

No compiler checks memory safety inside the kernel. These measures make up for part of that:

- strict compiler warnings that stop the build
- static analysis on every commit
- tests of kernel logic on the development system with AddressSanitizer and UndefinedBehaviorSanitizer
- random invalid system calls and messages as an automatic test
- keeping the kernel small, as described in [D2](D02-kernel-structure.md)

Rust does not prevent logic errors or devices that write directly to memory. The latter needs the IOMMU.

## Reconsider if

- Memory bugs in the kernel remain frequent despite these measures.
