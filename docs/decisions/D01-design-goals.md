# D1: Design goals

**Date:** 2026-12-23
**Status:** accepted

## Question

In which areas should LarixOS be better than existing Unix-like systems? This comes first because it shapes the kernel structure, the security model and the driver model.

## Options considered

| | Advantage | Situation in Linux |
|---|---|---|
| A | Programs get only the rights they are handed (capabilities) | A program starts with all rights of its user and can be restricted afterwards |
| B | A crashed driver restarts and the system keeps running | Most drivers run inside the kernel, so one bug can stop the machine |
| C | A stable driver interface | Deliberately has no stable driver interface inside the kernel |
| D | Memory-safe drivers and services around a small C kernel | Rust is used for some newer parts, but most of the kernel, drivers included, is C |
| E | Fast, structured messages between programs, built in | Pipes, sockets and Binder in the kernel. Desktops mostly use D-Bus on top |
| F | Updates that apply fully or not at all, with rollback | Not a kernel feature. Some distributions add it |
| G | A code base small enough for one person to read completely | Tens of millions of lines |

## Decision

B, C, D and E. The others remain possible later, as long as they do not get in the way of these four.

## Why

B, C and E support each other. If drivers are separate programs that talk to the system only through messages, they can be restarted, and the message protocol becomes the stable interface. D adds memory safety to the code that runs outside the kernel.

## What this makes harder

- Messaging and driver processes must work before the first file can be read from a disk.
- Messaging becomes the most performance-critical part of the system.
- Once the driver interface is frozen, old versions must keep working.
- B and D are complete only with an IOMMU, so the reference machine must have one.

## Reconsider if

- Message round-trip times stay too high for disk or network drivers after optimisation.
- Restarting drivers proves unreliable for most kinds of device.
