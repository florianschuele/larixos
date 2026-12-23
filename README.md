# LarixOS

LarixOS is a Unix-like operating system for x86-64 PCs. It is built around **Larix**, a small microkernel written in C. Drivers and system services run outside the kernel, as separate processes written in Rust.

> **Status: early development.** The basic architecture is decided. A first kernel image can be built, but it only halts the CPU and does not boot yet.

## Design goals

1. **Drivers that restart.** Each driver is its own process. When one crashes, a supervisor starts it again and the rest of the system keeps running.
2. **A stable driver interface.** Drivers talk to the system through a versioned message protocol, so existing drivers keep working when the kernel changes.
3. **Memory-safe drivers and services.** Only the small kernel is written in C. The code around it is Rust.
4. **Fast, structured messaging.** Message passing between processes is a core kernel feature, and its speed is measured continuously.

None of these is implemented yet. The roadmap below shows when each one is due.

## Roadmap

| Phase | Content | Status |
|---|---|---|
| 0 | Build system, QEMU image, debugging, automatic checks | in progress |
| 1 | Boot, serial and screen output, crash reports | planned |
| 2 | Interrupts, timer, keyboard | planned |
| 3 | Memory management | planned |
| 4 | Threads and scheduling | planned |
| 5a | User space, system calls, processes | planned |
| 5b | Messaging, first Rust program | planned |
| 6 | Driver processes and supervisor, storage, files | planned |
| 7 | C library, shell, basic tools | planned |
| 8 | Multi-core | planned |
| 9 | Real hardware, own UEFI loader, IOMMU | planned |
| 10 | Network, then version 1 of the driver interface | planned |

## Building

`make` builds the kernel image `build/larix.elf`. It needs Clang, LLD and GNU Make. There is no bootable disk image yet.

## Documentation

- [Architecture](docs/ARCHITECTURE.md)
- [Design decisions](docs/decisions/)
- [Third-party code](third_party/README.md)

## Licence

LarixOS is licensed under the [Apache License 2.0](LICENSE). The kernel and base system contain no GPL or LGPL code.
