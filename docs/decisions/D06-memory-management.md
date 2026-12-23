# D6: Memory management

**Date:** 2026-12-23
**Status:** accepted

## Question

How does the kernel track free memory, how does it access memory itself, and when do programs get theirs?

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

**Memory for programs**

| Option | For | Against |
|---|---|---|
| **Immediately** | Simple and predictable | Memory that is never used is taken as well |
| **On first use** | Saves memory | Running out of memory can hit a program at any access |

**Promising more memory than there is**

| Option | For | Against |
|---|---|---|
| **No, the request is refused** | A program notices at once that there is not enough | Fewer programs fit in at the same time |
| **Yes** | More programs fit in | When memory runs out, a program has to be killed |

## Decision

1. A bitmap with one bit for each page of 4 KiB.
2. All memory is mapped permanently.
3. Programs get memory immediately when they ask for it.
4. The kernel never promises more memory than there is. It refuses the request.

## Why

- All four are the simplest option, and a small kernel is a goal of its own.
- The bitmap is hidden behind a few functions, so it can be replaced without changing other code.
- Isolation comes from separate processes. They never see the permanent mapping.
- No driver or service is killed because another program needs too much memory.
- Without `fork` (D8), the main reason for memory on first use is gone.

## What this makes harder

- The kernel has to be correct, because nothing limits which memory it can change.
- Processor bugs such as Meltdown matter more when all memory is mapped. Affected CPUs need separate page tables for programs.
- Programs that reserve much more memory than they use need a way to reserve only addresses.

## Reconsider if

- Allocating pages shows up as a noticeable part of the message round-trip time or of starting a program.
