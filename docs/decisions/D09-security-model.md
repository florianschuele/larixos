# D9: Security model

**Date:** 2026-12-23
**Status:** accepted

## Question

How does the kernel decide what a process may access?

## Options considered

**What the kernel checks**

| Option | For | Against |
|---|---|---|
| **Users, groups and root** | Familiar | Every program can do everything its user can. A faulty driver that runs as root can do anything |
| **Capabilities**: a process can use only what it was given | Strong isolation by default, no users in the kernel | Every program has to be given what it needs |
| **Both in the kernel** | Familiar and strong | Two sets of rules that can contradict each other |

**Taking a right back**

| Option | For | Against |
|---|---|---|
| **Only by ending the process or deleting the object** | Simple | A single right cannot be withdrawn |
| **Each right at any time** | Full control | The kernel has to record who passed which right on to whom |

## Decision

1. The kernel checks only capabilities. Each process has a table of its rights, and programs refer to them by number, like file descriptors. A right can be passed on in a message, but not invented.
2. The kernel knows no users. Unix users and file permissions come later, in the file service.
3. A right ends with the process that holds it or with the object it refers to.

Addition (2026-12-27): a program at the console can see every process and end every one of them, and so can each program that it starts. It asks the supervisor, which alone has the right for that in the kernel. The other choice was that a program sees and ends only what was started from the same shell.

## Why

- A driver needs access to exactly its own device memory and interrupts, and to nothing else. Capabilities express this directly.
- A new process starts empty (D8), so handing out rights one by one is the natural next step.
- When a driver crashes, its objects disappear and all connections to it become invalid. No separate step is needed.

## What this makes harder

- The shell and the library have to pass on the right set of rights when they start a program.
- Unix programs expect to open any path. The library has to translate that into rights the process already holds.

## Reconsider if

- A right has to be withdrawn from a process that keeps running. Withdrawing single rights can be added later.
