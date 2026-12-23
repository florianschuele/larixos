# D4: CPU and portability

**Date:** 2026-12-23
**Status:** accepted

## Question

Which CPU does LarixOS support first, and how much should the code prepare for others?

## Options considered

| Option | For | Against |
|---|---|---|
| **x86-64** | Most PCs and laptops, excellent documentation | Decades of legacy at boot |
| **AArch64** | Cleaner design, inexpensive boards | ARM laptops are often poorly documented |
| **RISC-V** | Cleanest design | Hardly any laptops |

For x86-64 there was a second choice: x86-64 only, or x86-64 first with CPU-specific code kept separate.

## Decision

x86-64 first, with CPU-specific code kept separate:

1. All x86-64 code of the kernel lives in `kernel/arch/x86_64/`. An automatic check fails if assembly appears anywhere else in the kernel.
2. The rest of the kernel uses it only through a small set of functions: start-up, page tables, context switch, interrupts, timer, system call entry, and starting other cores.
3. There is no code for other CPUs until one is added, and there are no extra layers in advance.
4. Common code never relies on x86-64 memory ordering. Shared data always uses locks or explicit atomic operations.
5. Drivers reach hardware through a small library.
6. Messages use fixed-size types, so their layout is the same on every CPU.

## Why

LarixOS is meant to run on a PC or laptop, and most of them use x86-64. Keeping the CPU-specific code separate costs little now and avoids a large rework if a second CPU is added.

## What this makes harder

- Common code needs explicit atomic operations even where x86-64 would work without them.
- Mistakes in memory ordering may stay hidden until the code runs on another CPU.

## Reconsider if

- The separation gets in the way of the x86-64 code and no second CPU is planned any more.
