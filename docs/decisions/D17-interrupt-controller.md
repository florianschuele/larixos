# D17: Interrupt controller

**Date:** 2026-12-23
**Status:** accepted

## Question

A PC has two generations of interrupt controllers. Which one does the kernel use for its first interrupts, the timer and the keyboard?

## Options considered

| Option | For | Against |
|---|---|---|
| **PIC and PIT** | Little code, fixed port numbers | Only one CPU core. Has to be replaced for multi-core |
| **APIC** | Works with several cores, standard on all current PCs | Its registers must be mapped into memory, and the ACPI tables must be read to find it |

## Decision

The APIC from the start. The kernel does not support the PIC.

## Why

- Multi-core needs the APIC, so code for the PIC would be written only to be replaced.
- Mapping device registers and reading ACPI tables are needed later anyway.

## What this makes harder

- Two parts are needed earlier than planned: a simple way to map device registers, and a small ACPI table reader. Both stay independent of the open decision on memory management (D6).
- Machines without an APIC or without ACPI tables cannot run LarixOS.

## Reconsider if

- The reference machine starts with its local APIC in x2APIC mode. The registers are then accessed differently, and the kernel has to support that as well.
