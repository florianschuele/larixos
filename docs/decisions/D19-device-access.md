# D19: Access to devices

**Date:** 2026-12-24
**Status:** accepted

## Question

Drivers are normal processes (D11). How does a driver reach the ports and the interrupts of its device, and how does the system make sure that it reaches nothing else?

## Options considered

**I/O ports**

| Option | For | Against |
|---|---|---|
| **A system call for each access** | Little code in the kernel, and nothing that has to be switched together with a process | One entry into the kernel for each access |
| **The CPU lets the process use its ports directly** | Fast | More CPU-specific code, and a map of ports for each process |

**Interrupts**

| Option | For | Against |
|---|---|---|
| **The kernel blocks the line and notifies the driver, which allows the line again** | A driver that is slow or broken cannot be interrupted again and again | One more system call for each interrupt |
| **The kernel only notifies the driver** | One call fewer | A device that keeps its line active until it is served interrupts again at once, and the driver never runs |

**Where the rights come from**

| Option | For | Against |
|---|---|---|
| **The first program gets everything and makes narrower handles from it** | The kernel knows no devices | A system call for narrowing |
| **The kernel creates a handle for each device it knows** | No narrowing | The kernel needs a list of devices and grows with each one |

## Decision

1. A driver reads and writes ports with system calls. The kernel checks a handle that stands for a range of ports.
2. A driver asks for a notification for each interrupt of a line (D10). When the interrupt occurs, the kernel blocks the line. The driver allows it again with a system call.
3. The kernel gives the first program one handle for all ports and one for all interrupt lines. A system call creates a handle for a part of them, which can be given to a driver like every other handle (D9).

## Why

- Only old devices such as the PS/2 keyboard and the serial port use ports. Disks, USB and network cards use device memory, so the cost of a call for each access hardly matters.
- A blocked line protects the system from the driver. The kernel does not have to know how the device is quieted.
- Which driver gets which device is decided outside the kernel: from a fixed table at first, from ACPI and PCI later.
- When a driver ends, its handles disappear and its line is blocked (D9). A new process of the driver can take the line again.

## What this makes harder

- A driver has to allow its line before it asks the device what has happened. On lines that only report a change, a change while the line is blocked is lost.
- Devices that share one line need a single owner of that line, which passes the interrupts on.
- The first program can reach every device. It has to stay small and has to hand out no more than a driver needs.
- A driver with access to a device can still tell it to write anywhere in memory, until the IOMMU prevents that (phase 9).

## Reconsider if

- A device that matters uses ports so often that the system calls cost a noticeable part of its time. Direct access to ports can be added for single drivers.
