# D8: Unix compatibility

**Date:** 2026-12-23
**Status:** accepted

## Question

Which interface does the kernel offer to programs, and how does a new process start?

## Options considered

**Interface of the kernel**

| Option | For | Against |
|---|---|---|
| **POSIX in the kernel** | Well documented, programs fit directly | Files, pipes and signals would have to move into the kernel |
| **Own interface, POSIX in a library** | Small kernel, room for new ideas, Unix programs can still be ported | Two layers to design, some Unix behaviour is hard to imitate |
| **Compatible with Linux system calls** | Runs existing Linux programs unchanged | Several hundred calls to imitate, and a moving target |

**Starting a process**

| Option | For | Against |
|---|---|---|
| **`fork` and `exec`** | Shells and many older programs expect it | The kernel copies whole processes, and the copy inherits all access rights |
| **One `spawn` call** | Simple for programs | The kernel has to load program files and grows with every special case |
| **Building blocks** | Smallest kernel, a new process has only what it was given | More steps, which a library has to hide |

## Decision

1. The kernel has its own small interface. POSIX is provided by a library outside the kernel.
2. The kernel offers building blocks: create an empty process, map memory into it, grant access rights, and start it. The library builds `posix_spawn` from them. There is no `fork` in the kernel.

## Why

- Files and pipes are services outside the kernel (D2), so the kernel has nothing to do with most POSIX calls.
- A supervisor that restarts a driver decides exactly which rights the new process gets.
- Without `fork`, the kernel does not need copy-on-write.

## What this makes harder

- Programs have to be built for LarixOS. Finished Linux programs do not run.
- Programs that use `fork` have to be adapted. This mainly concerns shells.
- The building blocks are difficult to use directly, so the library matters early.

## Reconsider if

- An important program cannot be adapted. The library could then imitate `fork` by copying memory, without a change to the kernel.
