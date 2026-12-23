# D18: Real time

**Date:** 2026-12-23
**Status:** accepted

## Question

Does LarixOS promise how soon urgent work gets the CPU, and what has to be prepared for that now?

## Options considered

**The promise**

| Option | For | Against |
|---|---|---|
| **None** | Nothing to do | One long kernel operation or one busy program can delay sound, control loops and drivers for any length of time |
| **Soft real time**: the delay has an upper limit, which is measured | Fits the decisions so far. Enough for sound, video and control loops | The limit is measured, not proven. A missed deadline is possible, but rare |
| **Hard real time**: the upper limit is proven | Needed where a missed deadline is a failure | Every path through the kernel has to be analysed on known hardware. The firmware of a PC can stop the CPU at any time |

**Long operations in the kernel**

| Option | For | Against |
|---|---|---|
| **Kernel code can be interrupted by another thread** | Long operations delay nobody | Reverses D7, and needs locks everywhere |
| **Every operation has a fixed upper limit** | Keeps D7 and the single lock | Every system call has to be designed for it, and long work has to be split up |

**Unit of time in system calls**

| Option | For | Against |
|---|---|---|
| **Milliseconds** | Matches the timer of today | Too coarse for real time. Changing the unit later affects every program |
| **Nanoseconds** | Never has to change, whatever the timer can do | The kernel is only as exact as its timer |

**Who gets a high priority**

| Option | For | Against |
|---|---|---|
| **Every program chooses its own** | Simple | One program can block the whole system (D7) |
| **A program gets it from the one that starts it** | Works like all other rights (D9) | Whoever starts programs has to know how urgent they are |

## Decision

1. LarixOS aims at soft real time. The most urgent thread that can run gets the CPU within a known time. This limit is measured, not proven. Its value is set together with the reference machine (D14).
2. Kernel code is still never interrupted by another thread (D7). Instead, every kernel operation has a fixed upper limit, whatever a program asks for and however many objects exist. Longer work is split into steps, and a more urgent thread can run between them.
3. The automatic checks report the longest time for which the kernel has blocked interrupts, so that growth stays visible.
4. All times in system calls are in nanoseconds.
5. A program gets its priority from the program that starts it, and never a higher one than that program may use itself.
6. A service runs with the priority of its most urgent caller, and answers its callers in this order.

The steps follow the roadmap:

| Phase | Step |
|---|---|
| 5b | Times in system calls are in nanoseconds. The checks report the longest time with interrupts blocked |
| 6 | Long kernel operations are split up. Programs get priorities. Services run with the priority of their callers |
| 8 | The kernel lock serves the cores in the order in which they ask for it |
| 9 | The timer wakes threads at the exact time instead of at the next turn. The limit is measured on the reference machine |

## Why

- The decisions so far already fit. Priorities are fixed (D7). Programs get their memory immediately, so no access to memory has to wait for the kernel (D6). With synchronous calls, the kernel knows who waits for whom, notifications never block, and messages have a largest size (D10).
- A kernel that is never interrupted, but whose operations are all short, is a known way to real time. seL4 works like this.
- The unit of time is the only part that cannot be added later. It can only be changed, and then every program changes with it.
- A rule that is not measured does not last. The kernel size and the message round-trip time are already kept visible in the same way.
- Hard real time is out of reach on a PC and would rule out most of the hardware that LarixOS is meant for.

## What this makes harder

- Every new system call needs an upper limit. Work on many pages or many objects has to be split, and must leave everything in a valid state after each step.
- Some operations are too long today: creating memory clears up to 16 MiB at once, ending a process removes all its mappings at once, and several lists are searched from the start.
- Finding free pages in the bitmap takes longer when memory is nearly full (D6).
- A limit needs limits on how much a single program can create, which do not exist yet.
- A program with a high priority that never waits still blocks everything below it. Priorities have to be handed out with care.
- QEMU says little about times on a real machine. Before phase 9, the checks can only show whether the kernel got slower.

## Reconsider if

- Something needs a proven limit. This requires known hardware and an analysis of the kernel, and probably another CPU than a PC.
- Splitting up operations does not bring the limit low enough. Then kernel code has to become interruptible, which reverses D7.
- Desktop programs need a fairer division of the CPU (D7). It must then leave the highest priorities as they are.
