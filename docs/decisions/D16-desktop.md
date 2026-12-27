# D16: Desktop

**Date:** 2026-12-27
**Status:** accepted

## Question

How do programs show windows on the screen and get input from the keyboard and the mouse, which parts does that need, and in which order are they built?

Today the kernel prints all text on the screen of the boot loader, the keyboard driver delivers characters, there is no mouse, and programs have no memory that grows.

## Options considered

**1. Who puts the picture together**

| Option | For | Against |
|---|---|---|
| **a. No window system**: one program at a time owns the screen | Nearly nothing to build | Not a desktop. Programs have to trust each other with the screen |
| **b. The window service draws**: programs send requests such as "line" and "text" (as X11) | Little memory. The service knows what is in a window | Every drawing step is a message. The service grows with every kind of drawing, and all programs depend on its abilities |
| **c. Programs draw, the window service composes**: each window is shared memory that its program fills, and the service copies the windows onto the screen (as Wayland) | Large data is in shared memory, as everywhere else (D10). A program can reach only its own windows (D9). The service stays small | Memory for every window. Each program needs code for drawing, in a library |

**2. The messages between programs and the window service**

| Option | For | Against |
|---|---|---|
| **a. An own interface**, described like all others (D20) | Uses calls, notifications, handles and shared memory as they are. Versions as for drivers | Existing toolkits do not know it |
| **b. The Wayland protocol** | GTK, Qt and SDL speak it | Needs Unix sockets that carry open files, its own asynchronous format next to ours, and a far larger C library (D13) |

**3. The driver for the screen**

| Option | For | Against |
|---|---|---|
| **a. The screen of the boot loader**: memory with one pixel per 32 bits, as the firmware has set it up | Works in QEMU and on every PC with UEFI. A few hundred lines | One fixed size. No acceleration, and no signal when a picture is complete on the screen |
| **b. The graphics card of virtual machines** (virtio) | Sizes can change. Uses PCI as the disk driver does | Virtual machines only |
| **c. A driver for a real graphics chip** | Every size, several screens, acceleration | A very large driver for each family of chips |

**4. Where the driver for the screen runs**

| Option | For | Against |
|---|---|---|
| **a. Inside the window service** | One process less, no interface | A new graphics card means a new window service. No stable interface for screens (D1) |
| **b. A driver of its own**, which hands the memory of the screen to the window service | Another driver can replace it. It restarts alone (D11). The pixels still need no extra copy | One more interface to design |

**5. The mouse**

| Option | For | Against |
|---|---|---|
| **a. PS/2**, in the driver that has the keyboard controller | Same chip, same ports, in QEMU and in many laptops. No new hardware | The keyboard driver becomes a driver for two devices |
| **b. The input devices of virtual machines** (virtio) | Positions are absolute, which makes tests simple | Virtual machines only |
| **c. USB** | What most real mice use | Needs the USB drivers of phase 9 |

**6. What the keyboard driver delivers**

| Option | For | Against |
|---|---|---|
| **a. Characters**, as today | Nothing to change | No key that is held down, no arrow keys, no shortcuts, one layout for all |
| **b. Keys that go down and up**, by number. A library turns them into characters with a table for the layout | Everything a desktop needs. The layout can be chosen while the system runs | A new request in the interface of the keyboard. The console needs the library too |

**7. Drawing and the parts of a window**

| Option | For | Against |
|---|---|---|
| **a. An own small library**: rectangles, lines, pictures and text, and later buttons, lists and fields for text | Only as large as the programs need. No ported code (D3). Fits the interface of option 2a | Looks plain. Every part has to be written |
| **b. A ported toolkit in Rust** (for example Slint or egui, permissive licences) | Many finished parts | Expects a standard library and much more of the system than exists |
| **c. GTK or Qt** | The programs of other desktops | LGPL, so not part of the base system. Needs options 2b and a complete C library |

**8. Text**

| Option | For | Against |
|---|---|---|
| **a. The fixed font of the kernel**, as a table of pixels | Exists. Right for a terminal | One size. Not pleasant for longer texts |
| **b. Fonts with outlines** (TrueType), drawn by a ported Rust library with a permissive licence | Every size, smooth edges | Ported code that reads untrusted files. Needs a font with a free licence |

**9. Title bars and borders**

| Option | For | Against |
|---|---|---|
| **a. The window service draws them** | All windows look and behave the same. A program that hangs can still be moved and closed | The window service needs code for text and for the buttons |
| **b. Every program draws its own** | The window service only composes | A program that hangs cannot be moved. Each library has to bring them along |

**10. Arrangement of windows**

| Option | For | Against |
|---|---|---|
| **a. Side by side**, never on top of each other | Least code. No window covers another | Not what people expect of a desktop. Little room on a small screen |
| **b. On top of each other**, moved with the mouse | What people expect | The service has to know which parts of the screen have changed and what is on top there |

**11. After a restart of the window service**

| Option | For | Against |
|---|---|---|
| **a. Programs end** | Nothing to build | A failure of one service ends all programs with a window. Against the first design goal (D1) |
| **b. The handles for windows stand for nothing. The library creates the windows again and draws them** (as files do, D12) | Programs keep running and keep their state. The service needs no memory of the past | Windows come back in a standard place. Every program must be able to draw its whole window at any time |
| **c. The window service writes its state down** and reads it after its restart | Windows come back where they were | The service that has just failed reads what it wrote before it failed |

**12. The terminal**

| Option | For | Against |
|---|---|---|
| **a. The console service draws into a window** | One service, as today | One console for the whole system, so one terminal |
| **b. A terminal is a program with a window that offers the interface of the console** to the shell it starts. The rules for lines move into a library for both | Any number of terminals. The shell and the tools notice no difference (D13) | The console service is split into a library and two programs |

**13. Place in the roadmap**

| Option | For | Against |
|---|---|---|
| **a. Directly after phase 7** | Needs only what exists, in QEMU. Visible early | Delays several cores, real hardware and the network. On a real machine, only a PS/2 mouse works until USB exists |
| **b. After phase 10**, as phase 11 | The base is complete and reviewed. USB input, the exact timer and several cores are there | The desktop comes late |

## Decision

1. Each window is shared memory that its program fills. The window service in `services/windows` copies the windows onto the screen and draws nothing for programs.
2. Programs talk to the window service through an own interface, `interfaces/windows.larix`.
3. The first driver for the screen uses the screen as the boot loader has set it up.
4. This driver is a process of its own, in `drivers/display`, with the interface `interfaces/display.larix`. It hands the memory of the screen to the window service as a handle. The kernel keeps the screen only for the report about a crash.
5. The mouse is a PS/2 mouse first. The driver for the keyboard becomes the driver for the keyboard controller, with one interface for the keyboard and one for the mouse.
6. The keyboard driver reports keys that go down and up. A library turns them into characters.
7. Drawing and the parts of a window are own libraries in Rust: `lib/draw` for pixels and text, `lib/window` for windows and input, `lib/ui` for buttons, lists and fields for text.
8. Text uses the fixed font first. Fonts with outlines follow when the desktop works. Decided on 2026-12-27 for that step: the font is Go Regular (BSD-3-Clause), in `third_party/go-font`. Our own code in `lib/draw` reads the file and draws the outlines, as decision 7 says for all drawing, and no ported library does, as option 8b had it. The file is compiled into `lib/draw`. A setting in the image keeps all text in the fixed font, for the automatic tests, which read the fixed font from pictures of the screen.
9. The window service draws the title bars and borders, and moves, resizes and closes windows.
10. Windows lie on top of each other.
11. After a restart of the window service, the library creates the windows of a program again and draws them. After a restart of the driver for the screen, the window service draws everything again.
12. A terminal is a program with a window. It offers the interface of the console to the programs that it starts.
13. The desktop is phase 11, after the network. Changed on 2026-12-27: its steps are built now, after phase 8, because real hardware (phase 9) and the network (phase 10) need the reference machine first (D14). Until USB exists, only a PS/2 mouse works on a real machine.

Rights follow D9. A program sees the pixels of its own windows only, and gets the keys only while one of its windows is the active one. Reading the whole screen and reacting to keys everywhere need a handle of their own, which the desktop gets and other programs do not. Text that is copied goes through the window service.

The steps:

| Phase | Content | Done when |
|---|---|---|
| 11a | Screen and mouse: the driver for the screen, text of the console through it, the mouse, keys by number, memory that grows for programs | A program moves a pointer with the mouse while the shell works. The kernel prints nothing on the screen any more, but still its report about a crash. The picture is back after the driver for the screen was ended |
| 11b | Windows: the window service, its interface, and the libraries for windows and drawing | Two programs draw in a window each. Windows move over each other without flicker. Keys reach only the active window. Ending the window service or the driver for the screen at random moments leaves both programs running, and their windows come back |
| 11c | Terminal and parts of windows: the terminal, the library for buttons, lists and fields, copying text | `ls \| grep txt > out` works in a terminal window. Two terminals run a shell each, and Ctrl+C stops only the program in the active one |
| 11d | Desktop: a background, a bar that starts programs and shows the windows and the time, a program for files, an editor, a list of processes | After the start, the desktop appears. With the mouse alone, a person opens a terminal, changes a text file, saves it and switches the machine off |

The automatic tests type and move the mouse through the monitor of QEMU, as they type today, and compare parts of a picture of the screen. The checks report the time that the window service needs for one picture, as they report the round-trip time of messages.

## Why

- Shared memory for windows is the way that D10 names for large data, and it keeps drawing out of the window service. The service that every program with a window depends on stays small.
- Separation comes from the structure. A program holds handles for its own windows and for nothing else (D9).
- A driver of its own for the screen puts one more kind of device behind the stable interface (D1, D11). A driver for the graphics card of virtual machines or for a real chip can replace the first one later, and the window service does not change.
- The screen of the boot loader is there on every machine that the system can start on. The kernel uses it already.
- An own interface and own libraries follow D13 and D20: one language outside the kernel, no ported C, and every program reaches the system in the same way.
- Graphics is the hardest case for drivers that restart. Programs that keep their windows across a failure of the window service show the first design goal where people can see it.
- The terminal as a program keeps the promise of D13 that a program cannot tell the console from a file or a pipe.
- The desktop needs nothing from phases 8 to 10 in QEMU. It comes after them, because real mice need USB, a steady picture needs the exact timer, and version 1 of the driver interface should be reviewed before more kinds of devices are added.

## What this makes harder

- The kernel has to give the screen away and take it back for the report about a crash, without help from the driver.
- Every picture is drawn by the CPU. Large screens and moving pictures cost time, and nothing tells the window service when the screen has shown a picture, so a picture can tear.
- The size of the screen is fixed for as long as the first driver is the only one.
- The interface of the keyboard changes for all its callers. The console has to turn keys into characters by itself.
- Programs need memory that grows, which does not exist yet. A window of 1920 x 1080 pixels takes 8 MiB, and there is no limit for the memory of a program.
- Every program with a window has to be able to draw all of it again at any time.
- Fixed priorities have no notion of a program that a person is working with (D7). The window service and the drivers for input need a higher priority than programs, and a program that never waits still holds up the others of its priority.
- Existing programs for other desktops do not run. Each one would need the interface of Wayland on top of ours.
- The tests compare pictures. A changed font or colour changes many expected pictures at once.

## Reconsider if

- Software for other desktops is to run. Then the Wayland protocol is offered by a service on top of the window service, and the C library has to grow first (D13).
- Drawing with the CPU is too slow on the reference machine (D14). Then a driver for its graphics chip is needed.
- Programs that draw themselves again after a restart of the window service lose too much, for example the place of their windows. Then the window service writes that down.
- Desktop programs need a fairer division of the CPU than priorities allow (D7, D18).
