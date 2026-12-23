# D5: Boot method

**Date:** 2026-12-23
**Status:** accepted

## Question

How does the kernel get from the firmware into memory, and what does it receive when it starts?

## Options considered

| Option | For | Against |
|---|---|---|
| **Limine** | Reaches 64-bit kernel code quickly, with memory map and screen ready | An external component in the boot path |
| **Own UEFI loader** | Full control over the boot path | Extra work before the kernel does anything |
| **Limine now, own loader later** | Early progress, full control later | The hand-over is written twice |

## Decision

Limine now, a UEFI loader of our own later, planned for the move to real hardware in phase 9.

The kernel uses only a small start-up structure of its own, with the memory map, the screen and the location of the first programs. One file translates Limine's data into it. The later loader fills in the same structure directly.

## Why

- Kernel development can start without writing a loader first.
- Limine has a permissive licence that is compatible with Apache-2.0.
- The start-up structure keeps loader details out of the kernel, so replacing the loader affects one file.

## What this makes harder

- The hand-over is written twice.
- Until then, LarixOS depends on an external project for booting.

## Reconsider if

- Limine meets all needs on the reference machine, so that an own loader brings no practical benefit.
