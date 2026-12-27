# D7: Scheduling and multi-core

**Date:** 2026-12-23
**Status:** accepted

## Question

Which thread runs next, can kernel code be interrupted by another thread, and how does the kernel prepare for several CPU cores?

## Options considered

**Choosing the next thread**

| Option | For | Against |
|---|---|---|
| **Round robin** | Simplest | Urgent work waits as long as background work |
| **Fixed priorities** | Simple, predictable, urgent work runs first | A thread that never stops blocks all with a lower priority |
| **Fair share** | Good for desktops | Much more code, harder to predict |

**Interrupting kernel code**

| Option | For | Against |
|---|---|---|
| **No** | Few locks and race conditions | Every kernel function has to be short |
| **Yes** | Better response times during long functions | Locks everywhere |

**Several CPU cores**

| Option | For | Against |
|---|---|---|
| **One lock for the whole kernel** | Simple, no rewrite for multi-core | Only one core at a time runs kernel code |
| **Many small locks** | Fastest with many cores | Hard to get right |
| **Single core only** | Least work at first | Large rewrite later |

## Decision

1. Fixed priorities. Threads with the same priority take turns.
2. Kernel code is never interrupted by another thread.
3. One lock protects the whole kernel. It exists from the first thread on, although only one core is used until phase 8.

Three additions for phase 8 (2026-12-27):

4. All cores take their threads from one set of queues. The most urgent threads that can run are then always the ones that run. The other choice was a queue for each core, with threads that move between them: faster with many cores, but an urgent thread can wait while a less urgent one runs elsewhere.
5. The kernel lock stays the only lock, and it serves the cores in the order in which they ask (D18). Finer locks come only if measurements show that this lock holds the system back.
6. When memory is taken from a program, all other cores are interrupted and forget what they remember about addresses, and the core that takes the memory waits for them. The other choice was to interrupt only the cores that run this program.

## Why

- The three fit together. In a microkernel, kernel functions are short, so a single lock is rarely held for long.
- With fixed priorities, a driver can run at the priority of the program that waits for its reply. This is needed for fast messaging.

## What this makes harder

- Long operations in the kernel have to be split up.
- Programs must not get a high priority without control, because they could block the rest of the system.

## Reconsider if

- Cores spend a noticeable part of their time waiting for the lock.
- Desktop programs need a fairer division than priorities allow.
