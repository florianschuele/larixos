<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/logo-dark.svg">
  <img src="docs/logo.svg" alt="LarixOS logo" width="120">
</picture>

# LarixOS

[![check](https://github.com/florianschuele/larixos/actions/workflows/check.yml/badge.svg)](https://github.com/florianschuele/larixos/actions/workflows/check.yml)

LarixOS is a Unix-like operating system for x86-64 PCs. It is built around **Larix**, a small microkernel written in C. Drivers and system services run outside the kernel, as separate processes written in Rust.

> **Status: early development.** The basic architecture is decided. The kernel boots in QEMU, prints the memory map on the screen and the serial port, and shows a running clock. It runs several programs in C and Rust at once, each in its own address space, and stops only the one that does something forbidden. Programs can start others, share memory and exchange messages. A supervisor starts the other programs and restarts those that fail. The first driver runs as a process of its own: a keyboard driver in Rust, which other programs ask for the typed keys. A driver for virtual disks and a file service read and change files on a disk in the ext2 format. Programs are not started from files yet.

![The boot screen of LarixOS in QEMU: the logo, the name, the uptime and the memory map](docs/boot-screen.png)

## The name

*Larix* is the Latin and botanical name of the larch, and the origin of its German name, *Lärche*. The larch is a tough tree that drops its needles every autumn and grows new ones in spring. LarixOS is designed to treat its drivers the same way: they can fail and be replaced while the system stands.

The logo shows a tuft of larch needles around a small centre, like the drivers around the kernel. The short golden needle is growing back.

## Design goals

1. **Drivers that restart.** Each driver is its own process. When one crashes, a supervisor starts it again and the rest of the system keeps running.
2. **A stable driver interface.** Drivers talk to the system through a versioned message protocol, so existing drivers keep working when the kernel changes.
3. **Memory-safe drivers and services.** Only the small kernel is written in C. The code around it is Rust.
4. **Fast, structured messaging.** Message passing between processes is a core kernel feature, and its speed is measured continuously.

The first driver process, its restart after a failure, and the messaging underneath exist. The first interface of a driver is described in a file, from which the code for its messages is generated. It is a draft and will change. A shell runs at the console: it starts programs from the disk, connects them with pipes and sends their output into files. The roadmap below shows when each part is due.

## Roadmap

| Phase | Content | Status |
|---|---|---|
| 0 | Build system, QEMU image, debugging, automatic checks | done |
| 1 | Boot, serial and screen output, crash reports | done |
| 2 | Interrupts, timer, keyboard | done |
| 3 | Memory management | done |
| 4 | Threads and scheduling | done |
| 5a | User space, system calls, processes | done |
| 5b | Messaging, times in nanoseconds, first Rust program | done |
| 6 | Driver processes and supervisor, priorities for programs, storage, files | done |
| 7 | C library, console, shell, basic tools | done |
| 8 | Multi-core | done |
| 9 | Real hardware, exact timer, own UEFI loader, IOMMU | planned |
| 10 | Network, then version 1 of the driver interface | planned |
| 11a | Driver for the screen, mouse, keys that go down and up | done |
| 11b | Window service: each program draws its windows, the service composes them | done |
| 11c | Terminal in a window, buttons, lists and fields for text | done |
| 11d | Desktop: bar that starts programs, files, editor | done, except fonts with outlines |

Soft real time is not a phase of its own. Its steps are part of phases 5b to 9, as listed in [D18](docs/decisions/D18-real-time.md).

The steps of the desktop in phase 11 and the reasons for its structure are in [D16](docs/decisions/D16-desktop.md).

## Building

On Ubuntu 24.04, install the tools:

```bash
sudo apt install cmake ninja-build clang libclang-rt-18-dev lld llvm clang-tidy gdb qemu-system-x86 ovmf mtools fdisk e2fsprogs curl xz-utils
```

Rust comes from [rustup](https://rustup.rs). It installs the right version by itself during the first build.

| Command | Result |
|---|---|
| `./larix build` | Builds the disk image `build/larixos.img` and everything that the checks need |
| `./larix run` | Starts the image in QEMU with two CPU cores. The desktop appears in the window of QEMU, and the messages of the system in the terminal |
| `./larix demo` | Starts several small programs at once, one of which does something forbidden and is stopped |
| `./larix crash` | Starts a kernel that crashes on purpose, to show the crash report |
| `./larix debug` | Starts QEMU and stops in GDB at the first line of the kernel |
| `./larix check` | Runs all automatic checks: source rules, static analysis of C and Rust, unit tests, test kernels in QEMU, and a size report |
| `./larix test NAME` | Runs single checks, those whose names contain NAME. `./larix list` shows the names |
| `./larix endurance` | Allocates and frees memory at random for one hour |
| `./larix clean` | Removes what was built, except for the Rust programs |

The script `larix` is a short form: it shows the command of CMake or CTest that it runs, such as `cmake --build build --target run`. The first use prepares the folder `build` with `cmake -B build -G Ninja`.

The build is described in `CMakeLists.txt`, `cmake/Larix.cmake` and `tests/CMakeLists.txt` ([D22](docs/decisions/D22-build-system-and-scripts.md)). Removing the folder `build` removes everything.

The first run of `cmake` downloads the Limine boot loader and checks it against a fixed checksum.

## Documentation

- [Architecture](docs/ARCHITECTURE.md)
- [Diagrams](docs/DIAGRAMS.md)
- [Design decisions](docs/decisions/)
- [Third-party code](third_party/README.md)

## Licence

LarixOS is licensed under the [Apache License 2.0](LICENSE).