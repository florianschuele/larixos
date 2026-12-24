# D21: PCI devices

**Date:** 2026-12-24
**Status:** accepted

## Question

Disks, USB controllers and network cards are PCI devices. Who finds them, how are their settings reached, and how do they interrupt their drivers?

## Options considered

**Who finds the devices**

| Option | For | Against |
|---|---|---|
| **A service of its own, a bus driver** | The supervisor stays small. A bug is handled like in any other driver | One more program and one more interface |
| **The supervisor** | Fewer programs | The one program that nobody can restart grows with every kind of bus |
| **The kernel** | Simplest for drivers | It works safely outside, so it does not belong inside (D2) |

**Access to the settings of a device**

| Option | For | Against |
|---|---|---|
| **Through two ports** | Works with the handles for ports that exist (D19) | Only the first 256 bytes of the settings of each device, and only on x86-64 |
| **Through memory, at an address from the ACPI tables** | All settings, on every CPU | The kernel first has to pass on information from the ACPI tables |

**Interrupts**

| Option | For | Against |
|---|---|---|
| **Messages (MSI-X)**: the driver writes into its device which interrupt to send | Each device has an interrupt of its own | A new kind of interrupt line in the kernel |
| **One of four shared wires** | No new code in the kernel | Which wire a device uses is described in a part of ACPI that needs an interpreter, and several devices share one |
| **None, the driver asks again and again** | Nothing to build | Wastes CPU time and reacts late |

## Decision

1. A bus driver finds the PCI devices. It lists them for the supervisor, and reads and writes their settings for the drivers.
2. For now, the bus driver reaches the settings through the two classic ports. Access through memory follows together with the ACPI tables, in phase 9.
3. A PCI device interrupts its driver with a message. Some of the interrupt lines that the kernel hands out are for this (D19). The driver asks the kernel what the device has to send, and writes that into the device.

Two things follow from D19:

- The first program gets a handle that stands for all memory of devices. With it, the supervisor creates memory for the registers of one device and gives it to the driver.
- With the same handle, it creates memory that a device can read and write by itself. Only for such memory can a driver ask the kernel for the physical address. A driver copies data of other programs into and out of it.

## Why

- The supervisor restarts everything else, so everything that can be left out of it is.
- The ports reach everything that the first PCI driver needs, without a change to the kernel.
- An interrupt of its own for each device needs no knowledge about the wiring of the machine, which is the part of ACPI that is hardest to read.
- Memory that a device may use is set apart from the start. When the IOMMU limits what a device can reach (phase 9), this is the memory that it lets through.

## What this makes harder

- A driver has to copy data between the memory of its callers and the memory for its device. This costs time with large amounts of data.
- The kernel cannot block a device that sends messages. Only its driver can make it quiet.
- Until the IOMMU is in use, nothing checks which addresses a driver tells its device.
- The registers of the interrupt controllers are not set apart from those of other devices. The supervisor must not hand them out.
- Old PCI devices that cannot send messages do not work.

## Reconsider if

- Copying takes a noticeable part of the time of a disk or a network card. Then memory of callers can be made usable for devices, once the IOMMU checks it.
- A device that matters can only use a wire.
