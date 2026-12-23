# D6: Memory management

**Date:** 2026-12-23
**Status:** accepted for the kernel, open for programs

## Question

How does the kernel track free memory, and how does it access memory itself?

## Options considered

**Tracking free pages**

| Option | For | Against |
|---|---|---|
| **Bitmap** | Simple, finds connected pages, notices pages that are freed twice | Searching takes longer when memory is nearly full |
| **Free list** | Fastest for single pages | Connected pages are hard to find |
| **Buddy system** | Fast for blocks of any size | More code |

**Access to memory by the kernel**

| Option | For | Against |
|---|---|---|
| **All memory mapped permanently** | Simple and fast | A bug in the kernel can reach all memory |
| **Only what is needed** | A bug can do less damage | Every access needs a change of the page tables first |

## Decision

1. A bitmap with one bit for each page of 4 KiB.
2. All memory is mapped permanently.

## Why

- Both are the simplest option, and a small kernel is a goal of its own.
- The bitmap is hidden behind a few functions, so it can be replaced without changing other code.
- Isolation comes from separate processes. They never see the permanent mapping.

## What this makes harder

- The kernel has to be correct, because nothing limits which memory it can change.
- Processor bugs such as Meltdown matter more when all memory is mapped. Affected CPUs need separate page tables for programs.

## Still open

Both questions concern programs and are due before phase 5a:

- Do programs get memory immediately or on first use?
- May the system promise more memory than it has?

## Reconsider if

- Allocating pages shows up as a noticeable part of the message round-trip time or of starting a program.
