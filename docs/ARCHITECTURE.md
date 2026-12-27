# Architecture

This document describes the intended structure of LarixOS. Most of it is not implemented yet. Each section links to the decision record that explains the reasons.

## Overview

```text
Programs   shell, tools, applications                  any language
Library    turns Unix calls into messages
Services   files, network, driver supervisor           Rust
Drivers    keyboard, disk, network card, USB           Rust
---------- system calls and messages --------------------------------
Kernel     memory, threads, messages, access rights,   C and a little
           interrupts, timer                           assembly
---------------------------------------------------------------------
Hardware
```

LarixOS is the whole system. Larix is the kernel.

## Kernel

Larix is a microkernel ([D2](decisions/D02-kernel-structure.md)). Something belongs in the kernel only if it cannot work safely outside. That leaves:

- memory and address spaces
- threads and scheduling
- messages and access rights
- the interrupt controller, and forwarding interrupts to drivers
- the timer, the IOMMU and early debug output

File systems, network protocols and device drivers are not part of the kernel. The kernel is kept as small as possible. There is no fixed limit, but the automatic checks report its size so that growth stays visible.

## Languages

The kernel is written in C with a small amount of assembly. Drivers and services are written in Rust ([D3](decisions/D03-language.md)). The two languages meet only at the process boundary: they exchange messages and are never linked into the same program.

Ported C code, such as a C library, may run outside the kernel. It is listed as an exception in [third_party](../third_party/README.md). Our own C outside the kernel is one file, `lib/c/variadic.c`: it takes the arguments of `printf` apart, which Rust cannot do ([D13](decisions/D13-c-library-and-base-programs.md)).

## Messaging

Programs, services and drivers communicate through messages. Almost every operation passes through them, so message round-trip time is a central performance figure and is measured on every commit.

A call sends a message and waits for the reply. A notification only says that something has happened and never blocks the sender. Interrupts reach drivers this way. Small messages are copied, and large data goes through shared memory ([D10](decisions/D10-system-calls-and-messaging.md)).

Messages travel through channels. A service holds the handle that allows receiving, and its clients hold handles that allow calling. The service can attach a label to each client handle and gets it with every call, so it knows who calls or which object is meant. If a service crashes, everyone who waits for its reply gets an error at once.

What a service understands is written down in a description of its interface, in the folder `interfaces`. The build generates the code for both sides from it: for the service the functions it has to provide and the loop that calls them, for its callers one function for each request ([D20](decisions/D20-interface-descriptions.md)). The keyboard driver is the first one with such an interface.

Messages use fixed-size types, so their layout is the same on every CPU. They can also pass on access rights. A process can use only what it was given, and the kernel knows no users ([D9](decisions/D09-security-model.md)).

## Drivers

Each driver is a normal process. It receives access to the memory and interrupts of its own device and to nothing else. The rules are in [D11](decisions/D11-driver-model.md), and [diagrams](DIAGRAMS.md#drivers-and-the-supervisor) show how the parts work together.

So far, the supervisor exists as the first program of the system. It starts the other programs and restarts those that fail. A program that ends with the result 0 has finished, and every other end counts as a failure. The pause is 0 after the first failure and then 100 ms, 200 ms and 400 ms, and after five failures within a minute the program stays off. The first driver is the one for PS/2 keyboards, in `drivers/keyboard`. The supervisor gives it the ports of the keyboard controller, the interrupt lines of the keyboard and of the mouse, and a channel. Other programs ask it for keys through the interface in `interfaces/keyboard.larix`. The driver reports which key goes down and which one comes up, by the number of the key. The numbers are those of the USB standard for keyboards, so every kind of keyboard can use them. What a key means is decided by the program that reads it, with the library `lib/keymap`: it has a table for the layout of the keyboard, and follows the keys that are held down ([D16](decisions/D16-desktop.md)). The console does that for all programs that read what is typed.

The channel of a driver belongs to the supervisor and outlives a restart of the driver. After each start, the supervisor asks the driver for the version of its interface. A driver with another major version than expected stays off, and one that does not answer within a second counts as failed. When a driver will not run again, the supervisor closes its channel, so that callers get an error. Once a second, the supervisor asks every driver again. One that does not answer within a second is ended and counts as failed, like after a crash.

The supervisor has a small interface of its own, in `interfaces/supervisor.larix`: a program that its list names for it can ask it to end another program, which then starts again as after a crash. So far, only a test uses this, to end the disk driver while files are copied.

A test service crashes and hangs when it is asked to. Its caller checks that the service is there again each time, behind the same handle, and that a request which can be repeated succeeds although the service crashed while working on it.

- **Supervisor:** a service starts every driver, and the kernel notifies it when one ends. It also asks every driver regularly whether it still answers, and ends one that does not.
- **Restart:** a crashed driver starts again, after a pause that grows with each crash. After too many crashes the device counts as failed, and the rest of the system keeps running.
- **Channels:** the channel of a driver belongs to the supervisor. A new process of the driver receives from the same channel, so its clients keep their handles.
- **Requests in progress:** the description of an interface says for each request whether it can be repeated. These are repeated after a restart, all others return an error.
- **Stable interface:** the driver interface is a versioned message protocol, not a set of kernel functions. Each kind of device has its own version. A minor version only adds, a major one can change anything. Version 1 will be frozen only after keyboard, disk, USB and network drivers have used it, and a major version is removed only by a recorded decision.
- **First drivers:** until there is a file system, the boot loader loads them as separate files.
- **Hardware access:** drivers reach hardware through a small library, because x86-64 port access does not exist on other CPUs.
- **Rights for devices:** the kernel knows no devices. The first program gets one handle for all ports and one for all interrupt lines, and makes a narrower one for each driver ([D19](decisions/D19-device-access.md)). A driver reads and writes its ports with system calls. An interrupt arrives as a notification and blocks its line until the driver allows it again. A test drives the clock chip of the PC in this way, and the keyboard driver uses it.
- **Memory of devices:** a third handle of the first program stands for all memory of devices. With it, the supervisor creates memory for the registers of one device, and memory that a device can read and write by itself. Only for the second kind can a driver ask where it is. Some interrupt lines are for devices that interrupt by sending a message, as PCI devices do ([D21](decisions/D21-pci-devices.md)). The disk driver is the first one that uses all of this.
- **PCI:** the bus driver in `drivers/pci` finds the devices on the PCI buses and offers the interface in `interfaces/pci.larix`. Through it, the supervisor can do everything, a driver can read and change the settings of its own device, and other programs can only look at the list. The bus driver tells them apart by the label of the handle that a caller uses. The program `hardware` prints the list. The virtual machine of the tests has a second, empty disk, which appears there.
- **Disk:** the driver in `drivers/disk` is for the disks of virtual machines, which follow the virtio standard. The supervisor looks for its device in the list of the bus driver and gives the driver the registers of the device, an interrupt line for messages, memory that the device can use, and a handle for the bus driver that is valid for this device only. Through the interface in `interfaces/disk.larix`, other programs ask for the size of the disk and read and write single blocks of 512 bytes. The driver works on one block at a time: it hands the request to the device, and the caller waits until the device interrupts. A block travels inside a message for now, not through shared memory. A test writes blocks and reads them back.

**IOMMU:** a separate process alone does not fully contain a driver. A faulty driver could still tell its device to overwrite kernel memory through DMA. Isolation is complete only once the IOMMU limits which memory each device can reach. This is planned for phase 9.

## Files

The first format on disks is ext2, and the code for it will be a part of the file service ([D12](decisions/D12-file-system.md)). A write is done when the data is on the disk, and a program gets a handle for each file it opens.

The library `lib/ext2` reads files and directories from a disk in this format, writes into files, and creates and removes files and directories. It sets no times, because the system has no clock for the time of day. It needs no operating system, so its tests run on a normal computer, against disks that the tools of Linux have created and filled. After our code has written to such a disk, the tests let `e2fsck` check it.

The file service in `services/files` uses this library on top of the disk driver, and offers the interface in `interfaces/files.larix`:

- **With a path:** open a file or a directory, create a file, create a directory, remove either of them, give either of them another name or move it into another directory. These requests need the handle of the service itself.
- **With an open file:** read a part of it, write a part of it, list a directory, close.

All handles for open files lead to the channel of the file service. They differ in their labels, which tell it which open file a request is about and whether the handle allows writing. A program that is given an open file can therefore use this file only, and only write to it if the handle says so. A file or directory cannot be removed as long as it is open.

When the file service starts again after a failure, it has forgotten which files were open. The old handles then stand for nothing, also not for files that are opened later: their requests fail, and a program opens its files again ([D12](decisions/D12-file-system.md)). A test ends the file service while files are open and checks this.

At most 32 files can be open at once, and the file service does not notice when a program ends without closing its files. A request only says whether it worked, not why it did not.

The disk of the tests is created during the build with a few files. A test program reads and changes them through the whole chain: file service, disk driver, bus driver, device. The virtual machine of most tests forgets what was written when it ends. One test keeps it: a program writes a file, the machine starts again, the program compares the content, and `e2fsck` checks the disk afterwards. Another test copies a file again and again while the disk driver, the bus driver and the keyboard driver are ended three times each. The file service notices nothing of it but the time it takes, because its requests to the disk driver are sent again, and all copies and the disk are right afterwards. Keys that are typed after that still arrive at the program that waited for them all the time.

The device can still work on a request when its driver is ended, and then writes into memory that the driver does not own any more. The virtual machine does not show this, and only the IOMMU will prevent it (phase 9).

To measure the registers of a device, the bus driver has to switch the device off for a moment, and a request that the driver of the device has handed to it can get lost then. So the bus driver measures a device only when the supervisor or the driver of that device asks for its registers, which they do while the driver starts. When the bus driver starts again, it leaves the devices alone that other drivers are working with.

A service that waits for an answer of the driver below it cannot answer the supervisor either. The supervisor does not take that for hanging: the first time a service does not answer, it ends the one that this service calls. The new process of that one gets the request again, and the service that waited goes on. Only a service that still does not answer at the next check is ended itself ([D11](decisions/D11-driver-model.md)). The price is that a driver is ended once without reason when the service above it hangs by itself.


## Pipes

A pipe carries bytes from one program to another. The pipe service in `services/pipes` offers the interface in `interfaces/pipes.larix`: it creates a pipe and returns two handles, one for each end. Reading, writing and closing have the same numbers and fields as for files, so a program can use an end of a pipe where it expects an open file ([D12](decisions/D12-file-system.md)).

- **Waiting:** reading waits as long as the pipe is empty, and writing as long as it has no room. A pipe holds 2048 bytes, and a piece of up to 1000 bytes goes in as a whole.
- **The end:** when the end for writing is closed and the pipe is empty, reading returns 0 bytes. Writing fails when the end for reading is closed.
- **Limits:** at most 8 pipes exist at once, and at most 8 requests wait at the same time. An end is closed by a request, for all handles that stand for it. The service does not notice when a program ends without closing, so a reader can then wait forever. A request that gave up waiting because of its time limit is still carried out later.

A test sends bytes through pipes with one program. The shell connects programs with them.

## Console

The console is the keyboard and the screen as one place to read from and to write to ([D13](decisions/D13-c-library-and-base-programs.md)). The service in `services/console` offers the interface in `interfaces/console.larix`. Reading, writing and closing have the same numbers and fields as for files, so a program cannot tell the console from a file or a pipe.

- **Typing:** the console shows what is typed, and the line can be corrected: with backspace and delete, and with the arrow keys, home and end, which move in the line. Arrow up and down bring back the last eight lines that were typed. The console does this, and not the shell, so every program that reads lines has it ([D13](decisions/D13-c-library-and-base-programs.md)). A program that reads gets a line only when Enter has ended it, never more than one line at a time, and can take a line in pieces.
- **Ctrl+D** ends the input: the reader gets what is typed so far, and 0 bytes if that is nothing, which programs take as the end of a file.
- **Ctrl+C** stops what is going on. The console throws away what is typed and not read, the readers that wait get 0 bytes, and the console notifies the shell, which has asked for that. The shell ends the programs of the line that is running, because only it knows which ones it has started ([D13](decisions/D13-c-library-and-base-programs.md)). A program cannot catch this or clean up first. One that reads the console sees the end of its input and can end by itself before that.
- **Single keys:** a program that draws the whole screen by itself asks the console for single keys. Every key then goes to the readers at once, nothing is shown, and nothing can be corrected. Such a program can also take the keys that are there without waiting for one. Ctrl+C switches back to whole lines, and so does the shell before each prompt.
- **Keys:** the console must not wait for the keyboard, because programs write while nobody types. So the keyboard driver notifies the console when keys have arrived, and the console then fetches them with a request that does not wait. The supervisor gives the driver the handle for these notifications at each start, so nothing has to be set up again after a restart of either of them.
- **Screen:** the console draws its text into the memory of the screen, which it gets from the driver for the screen (see the section about the desktop). It keeps what the screen shows as rows and columns of characters, so it can draw everything again when that driver has started again. It knows three sequences of characters that terminals know too: one moves the position to a place, one erases the screen, and one erases the rest of a line. Every text also goes to the serial port, through the kernel. In a system without a driver for the screen, the kernel shows the text as before.
- **Limits:** a line has at most 255 bytes, and the console keeps 1024 bytes of complete lines until they are read. Enter does nothing while there is no room. All programs read from the same console, and whoever asks first gets the next bytes. Only one program is told about Ctrl+C, the last one that has asked for it.

A test types two lines and corrects one of them. A program reads them through the interface for files and writes to the console in the same way.

## Programs for people

The C library is our own and written in Rust ([D13](decisions/D13-c-library-and-base-programs.md)). Its lower layer is the library `lib/unix`, for programs in Rust. It contains no `unsafe` code and builds on the library for drivers and services. The upper layer, `lib/c`, is the interface for programs in C.

- **Six handles:** a program finds its input, its output, its place for errors, the file service, the pipe service and the supervisor at its first six places. Whoever starts it decides what the first three lead to: the console, a file or an end of a pipe. The program uses all of them in the same way and cannot tell them apart.
- **Files:** a program opens and creates files by their path, and reads and writes where the last access has ended. The file service itself knows no positions, so the library keeps them.
- **Arguments:** the starter writes them into one page, which it maps into the new program at a fixed address, for reading. The kernel hands the number of their bytes to the first code of the program. By convention, the first argument is the name of the program.
- **Current directory:** a path that does not start with a slash begins in the current directory of the program. This is a text that the library keeps: it turns every path into a whole one from the top directory, also with `.` and `..` in it, before the file service gets it. A new program starts in the current directory of its starter, which is in the page in front of the arguments. It is a convenience and protects nothing: a program can name every path from the top.
- **Starting a program:** the library reads a file such as `/bin/ls` from the disk, loads it into a new process, gives it the six handles and the arguments, and starts it. The kernel has no `fork` ([D8](decisions/D08-unix-compatibility.md)).
- **Limits:** when two programs write into the same file, each one counts its own position, so the second one overwrites what the first one has written. A program is read from the disk in pieces of 1000 bytes.

The supervisor gives the first such program the console three times, the file service, the pipe service, and a handle for itself. This handle allows to ask for three things: switching the machine off, the list of processes, and the end of one of them. A test starts a program from the disk twice: once with the console as its output, and once with a file, whose content it checks afterwards.

The library `lib/c` gives programs in C the functions with their usual names. The build makes one file of it, `libc.a`, and links it to every such program. The header files are in `lib/c/include`.

- **What is there:** `open`, `read`, `write`, `close`, `unlink`, `rename`, `mkdir`, `rmdir`, `pipe`, `chdir`, `getcwd`, `posix_spawn`, `waitpid`, `exit`, `puts`, `putchar`, `printf`, `dprintf`, `snprintf`, `strlen`, `strcmp`, the functions for plain memory such as `memcpy`, and `errno`. A program gets its arguments in `main`.
- **A thin layer:** each function turns pointers and numbers from C into the values of `lib/unix` and calls it. Only this layer needs `unsafe` Rust. It keeps the table that gives open files their numbers.
- **One C file:** a function that takes any number of arguments, such as `printf`, cannot be written in the Rust that the project uses. So `lib/c/variadic.c` takes these arguments apart, each one into a number of 64 bits, and a Rust function reads the format and writes the text. The build puts both parts into `libc.a`.
- **No `fork`:** a program starts another one with `posix_spawn` ([D8](decisions/D08-unix-compatibility.md)). The new program gets the input, the output and the place for errors of its starter.
- **Limits:** `printf` knows no numbers with a fraction, and at most 16 values in one call. There is no `malloc` and no `FILE`. At most 16 files are open at once. `posix_spawn` takes no settings and no environment. Closing one of the three files from the start only gives up the number.

A test program in C uses all of this. The shell starts it from the disk in its test.

The shell in `programs/shell` reads lines and runs the programs that they name. A name without a slash stands for the file with this name in `/bin`.

- **A line** is the name of a program and its arguments, with spaces between them. The shell waits until the program has ended, and says so if it has failed.
- **Quotes** keep spaces in one argument: `"two words"`. Single quotes keep everything as it is. In double quotes and outside of quotes, a backslash takes the next character as it is.
- **Pipes:** `A | B` runs two programs at the same time. What A writes to its output, B reads from its input. Up to four programs can be connected like this. The shell creates the pipes and keeps their ends. The kernel notifies it when one of the programs ends, and it then closes the end that this program wrote to, so that the next one sees the end of its input.
- **Output into a file:** `> PATH` in a line sends the output of the last program into a file, which is created or replaced. `>> PATH` writes behind the end of the file. The program gets the handle of the file as its output and notices nothing.
- **Input from a file:** `< PATH` lets the first program read a file as its input.
- **Inside the shell:** `echo` writes its arguments, `cd` changes the current directory, `pwd` writes it, `help` lists what the shell can do, and `exit` ends the shell. The prompt shows the current directory. A line that starts with `#` is a comment.
- **Scripts:** started with the path of a file, the shell reads its lines from this file and shows no prompt.
- **Tools:** `ls` lists the names in directories, `cat` writes the content of files to its output, and `grep` writes the lines that contain a text. `cp` copies a file, `mv` gives a file or a directory another name or moves it into another directory, `rm` removes files, and `mkdir` and `rmdir` create and remove directories. `shutdown` switches the machine off, `ps` lists the running processes, `kill` ends the one with a number, and `top` shows the processes again and again, the one that uses the CPU most at the top, until `q` is pressed. The arrow keys choose a process there, and `k` ends it.
- **Limits:** there are no variables and no patterns for names such as `*.txt`. `grep` looks for a plain text, not for a pattern, and a line of more than 255 bytes counts as several lines.

The system that the target `run` starts has the desktop (see the section about it), and a shell in every terminal. A system without windows has the shell at the console. The supervisor starts it when the programs that only do one piece of work have ended, so that its prompt comes after their messages. It starts the shell again whenever it ends, also after `exit`.

**Switching off:** the program `shutdown` asks the supervisor. The supervisor ends all programs, which loses nothing, because every write to a file is on the disk when it is answered. Then it asks the kernel, with its handle for all ports: who has that can do everything with the machine anyway. The kernel writes the value that stands for "off" to the ports that the firmware names in its ACPI tables. Every program at the console can ask for this, and every program that it starts.

**Processes:** the kernel gives every process a number, counts the memory that is mapped into it, and adds up the time for which it has used the CPU, at every switch to another thread. It tells this about one process at a time, and ends a process by its number, for whoever has the handle for all ports. That is the supervisor, which answers `ps` and `kill` for every program at the console: such a program can see and end every process ([D9](decisions/D09-security-model.md)). A service that is ended like this starts again, as after a crash. The kernel goes through the list of all processes for each question, so a list of n processes takes n times n steps.

A test lets the shell carry out the commands in `tests/script`, which the build puts on the disk, and checks what comes out.

## Desktop

The desktop is phase 11 ([D16](decisions/D16-desktop.md)). Its first step has started. What exists:

- **The screen leaves the kernel:** the supervisor asks the kernel for the screen once. The kernel gives it the memory of the screen and its layout, and draws on the screen no more. It takes the screen back, empty, only for the report about its own crash. Messages of drivers and of the supervisor therefore appear on the serial port only.
- **The driver** in `drivers/display` gets the memory from the supervisor, and the layout as arguments. It does not draw: through the interface in `interfaces/display.larix`, it tells the layout and hands the memory on. It starts with an empty screen and notifies the program that draws, which is the console for now.
- **Drawing** is in the library `lib/draw`: areas of one colour, and text in the fixed font of the kernel.
- **Keys by number:** the keyboard driver reports keys that go down and up, and the library `lib/keymap` turns them into characters. Only the US layout exists.
- **Mouse:** the driver in `drivers/keyboard` is the driver for the keyboard controller, which also has the PS/2 mouse. It offers two interfaces in one channel, `interfaces/keyboard.larix` and `interfaces/mouse.larix`, and the label of the handle that a caller uses tells which one it speaks. A program asks for what the mouse has done: how far it has moved, and which buttons are held down. A test program moves a square over the screen with it, beside the console.
- **Memory that grows:** a program can use the types of Rust that need memory while it runs, such as lists and texts of any length. The library for programs asks the kernel for memory in large pieces and hands out small ones, and uses again what a program gives back. There is no limit for the memory of a program yet.
- **Reading the screen in tests:** the test runner takes a picture of the screen of the virtual machine and reads the text in it with the same font. A test types commands, ends the driver for the screen, and checks that the earlier text is on the screen again.

What is planned:

- **Screen:** a driver of its own, in `drivers/display`, has the screen as the boot loader has set it up. It hands the memory of the screen to the window service. The kernel keeps the screen only for the report about a crash.
- **Windows:** each window is shared memory that its program fills. The window service in `services/windows` copies the windows onto the screen, draws their title bars and borders, and moves, resizes and closes them. Windows lie on top of each other.
- **Input:** the driver for the keyboard controller also drives a PS/2 mouse, and reports keys that go down and up. A library turns keys into characters. The window service sends input to the active window only.
- **Rights:** a program sees the pixels of its own windows only. Reading the whole screen needs a handle of its own ([D9](decisions/D09-security-model.md)).
- **Libraries:** `lib/draw` for pixels and text, `lib/window` for windows and input, and `lib/ui` for buttons, lists and fields for text. All are our own and written in Rust. `lib/text` has the rules of a console: the line that is typed and text in rows and columns. The console of the system and every terminal use it.
- **Restart:** after a restart of the window service, the library creates the windows of a program again and draws them. After a restart of the driver for the screen, the window service draws everything again.
- **Terminal:** a program with a window, which offers the interface of the console to the programs that it starts. Any number of terminals can run. Where there are windows, the console of the system shows its text on the serial port only.
- **Desktop:** the program `desktop` has a bar at the lower edge of the screen. It starts the terminal, the window with the files and the list of processes, has a button for each window, shows the date and the time, and switches the machine off. The supervisor gives it a handle for the window service that no other program has: only with it, the window service makes a bar, lists the windows of other programs and lets a program choose the active one.
- **Programs with windows:** `browser` shows the files of a directory and opens a file in `editor`, which changes a text file and saves it. `processes` lists the processes and ends the one that is chosen. All are made with `lib/ui`.
- **Time:** the driver in `drivers/clock` reads the date and the time from the clock chip.
- **Fonts:** labels, buttons, lists, the bar and the title bars use a font with outlines, Go Regular, with smooth edges. `lib/draw` reads the font file, which is a part of the library, and turns the outlines into pixels with its own code, in whole numbers. Text that is typed, in a terminal, a field or the editor, keeps the fixed font, and so does text in columns. An image with the file `fixed-font` shows all text in the fixed font: the automatic tests use that, because they read the fixed font from pictures of the screen.
- **Copying text:** the window service keeps the text that was copied last. Only the program of the active window can set it or fetch it.
- **Windows of ended programs:** the window service removes the windows of a program that has ended without closing them. It notices that because a notification to that program fails.

## CPU support

x86-64 is the first and currently only target ([D4](decisions/D04-cpu-and-portability.md)). All CPU-specific kernel code lives in `kernel/arch/x86_64/`. The rest of the kernel reaches it through a small set of functions.

## Boot

The kernel is started by the Limine boot loader, which will later be replaced by a UEFI loader of our own ([D5](decisions/D05-boot-method.md)). Only the code in `kernel/boot/` knows the boot loader. It fills in a small start-up structure, defined in `kernel/include/boot.h`, and the rest of the kernel reads only that. So far it contains the memory map, the screen, the first programs, and the locations of the kernel and the ACPI tables.

## Memory

The kernel tracks free memory with a bitmap and maps all memory permanently ([D6](decisions/D06-memory-management.md)). It sets up its own page tables early during start-up. The upper half of the address space belongs to the kernel, the lower half is reserved for programs.

| Address | Content | Access |
|---|---|---|
| `0000000000010000` | memory of the current program | as requested, but never write and execute at once |
| `ffff800000000000` | all memory, permanently mapped | read, write. Firmware data and the kernel itself only read |
| `ffffffff80000000` | kernel code | read, execute |
| | constants | read |
| | variables, first stack | read, write |
| `ffffffffa0000000` | stacks of threads | read, write |
| `ffffffffc0000000` | device registers | read, write, not cached |

The boot loader chooses the address of the permanent mapping, so it can differ. No memory is both writable and executable through these mappings. The page below each stack is not mapped, so a stack overflow leads to a crash report.

## Threads

The thread with the highest of 32 priorities always runs. Threads with the same priority take turns of 10 milliseconds ([D7](decisions/D07-scheduling-and-multi-core.md)). Each thread has its own kernel stack.

One lock protects the whole kernel. Its holder is never interrupted, so kernel code needs no other protection. Another thread takes over only when the current one waits, sleeps, yields, ends or releases the lock. A CPU core blocks its interrupts while it holds the lock, and the other cores wait for it.

## Several CPU cores

All cores of the machine run threads ([D7](decisions/D07-scheduling-and-multi-core.md)). The boot loader starts the other cores and keeps them waiting. The kernel takes them over early, before it uses the memory of the boot loader for other things, and lets them join when the first core is ready. Up to eight cores are used.

- **One queue:** all cores take their threads from the same queues, one for each priority. So the most urgent threads that can run are the ones that run, on whichever cores. A thread can go on at another core than the one at which it stopped.
- **One lock:** the kernel lock is still the only one. A core that wants it takes a number and waits until this number is served, so the cores get the lock in the order in which they have asked ([D18](decisions/D18-real-time.md)). The lock belongs to the core and not to the thread: it stays held when the core switches to another thread.
- **Waking a core:** when a thread is left waiting while another core runs something less urgent, that core gets an interrupt and takes the thread. This is decided when a core knows what it runs itself, not at the moment in which a thread becomes ready: a program that calls a service and waits for the reply hands its core to the service, and no other core has to wake up for that.
- **Ending a thread:** a thread that has to end can be running a program on another core. That core gets the same interrupt and notices on its way back to the program.
- **Memory that is taken away:** a core remembers the addresses of the program that it runs. When memory is taken from a program, all other cores are interrupted and forget what they remember, and the core that takes the memory waits for them. Only then can the memory get a new owner. A core that waits for the kernel lock cannot be interrupted, so it looks for this request while it waits.
- **Each core has its own:** the thread that it runs, a stack for the start of system calls, the tables that the CPU needs for interrupts, and its timer. A core with nothing to do does not handle the interrupts of its timer: the first core keeps the time and wakes the sleeping threads.
- **A crash of the kernel** stops all other cores before the report is printed.
- **Limits:** the interrupts of devices all arrive at the core that connected them. With one lock, only one core at a time is in the kernel, so several cores help programs that calculate, and not programs that mostly ask the kernel or services for something. A virtual machine with many more cores than the computer under it is very slow, because each core waits until the computer runs the virtual core whose turn it is.

The kernels for tests of the order of threads still use one core. A test checks that every core runs threads, with one, two and four cores. The tests of the whole system run again with two cores, and the larger ones with four and eight, as far as the computer that runs them has cores for that. On one core, a message and its reply take about 4 percent longer than before, because the kernel now asks the CPU which core it is.

## Real time

LarixOS aims at soft real time ([D18](decisions/D18-real-time.md)): the most urgent thread that can run gets the CPU within a known time. This limit is measured, not proven.

Kernel code is never interrupted by another thread. So every kernel operation must have a fixed upper limit, whatever a program asks for. Longer work is split into steps. The automatic checks report the longest time for which the kernel has blocked interrupts, separately for its longest operations.

| Step | Phase | Status |
|---|---|---|
| Times in system calls are in nanoseconds | 5b | done |
| The checks report the longest time with interrupts blocked | 5b | done |
| Long kernel operations are split up | 6 | done, except for printing |
| A program gets its priority from the program that starts it | 6 | done |
| A service runs with the priority of its most urgent caller | 6 | done |
| The kernel lock serves the cores in the order in which they ask | 8 | done |
| The timer wakes threads at the exact time, not at the next turn | 9 | planned |
| The limit is measured on the reference machine | 9 | planned |

A process has a priority from 1 to 31. A new process gets the one of the process that creates it, which can give it a lower one before the start, but never a higher one than its own. The first program has the highest priority. The supervisor gives all programs that it starts the same lower one for now, so none of them can keep it from ending a program that never waits.

A service is as urgent as its most urgent caller. Without this, a program of middle priority that never waits could hold up an urgent program for any length of time, by keeping a less urgent service from running that the urgent program waits for.

- **Order:** a service receives the most urgent waiting caller first, and among equally urgent ones the one that has called first.
- **Lending:** a caller lends its priority to the thread that has received from the channel last, for as long as it waits. If that thread waits for a reply itself, the priority goes on to the service that it has called, through up to eight services.
- **Giving back:** when a caller has its reply or gives up, the service gets the priority of its most urgent remaining caller, or its own.
- **Limits:** a service that has never received yet gets nothing lent. A service that receives from several channels can lose what callers of another channel have lent it when it answers one. Both cost time, not correctness.

Long work in the kernel releases the kernel lock for a moment at points where everything is in a valid state. Interrupts can occur there, and a more urgent thread can run. If the timer interrupts the kernel in such a moment, the thread still finishes its work before it can be ended.

- **New memory** is cleared in pieces of 256 KiB.
- **Mapping and unmapping** go on in pieces of 128 pages. Only one thread at a time changes the address space of a process, and others wait for it. The program of that process can run in between and then sees a part of the memory.
- **The end of a process:** its own thread unmaps the memory of the program, in the same pieces and with the priority of the process. What is left is done at once when the next thread takes over: closing the handles and freeing the page tables.
- **Not split:** printing a long text and the report about a crash, until a service for the console exists (phase 7). A process that was never started gives its memory back at once when it disappears.
- **Limit:** a thread that waits to change an address space does not lend its priority to the thread that is changing it.

The checks report these times for the largest cases. In the virtual machine, the end of a process with 512 MiB of mappings blocked interrupts for about 100 ms before and for about 1 ms now, and creating, mapping or unmapping 16 MiB for 2 to 5 ms before and for less than 0.2 ms now.

## Programs and system calls

Each process has its own address space. Programs run in the unprivileged mode of the CPU, so they can neither use the memory of the kernel nor block interrupts or access devices. If a program does something forbidden, the kernel prints a report and ends only this program.

A program calls the kernel with the instruction `syscall`. The calls are listed in [syscall.h](../kernel/include/syscall.h). The kernel never uses an address from a program directly. It looks up in the page tables of the process where the memory is, so a wrong address only leads to an error.

Programs refer to processes, memory and channels by numbers, called handles. Each process has its own table, which also says what the process may do with each object. A program can use only what is in its table, and can pass a handle on with the same or fewer rights.

A program starts another one from building blocks: it creates an empty process and memory, fills the memory, maps it into the process, gives it handles and starts it. Memory that is mapped in several processes is shared.

Whoever may control a process can also end it at any time. From that moment on it does not run as a program any more, whatever it was doing. If it was waiting in the kernel, it gives that up first, and then everything it used becomes free. The same program can ask for a notification when a process ends, in whatever way. This is how the supervisor learns that a driver has crashed.

Until there is a file system, the boot loader loads the first programs together with the kernel. The kernel starts only the first one, which is the supervisor. Its first handle is for a list of all other files, the next three are for all ports, all interrupt lines and all memory of devices, and it has one more handle for each file. It gets nothing at a fixed address. Programs are in the ELF format, with fixed addresses and without shared libraries.

There are no limits yet for how much memory a single program can use.

Programs in Rust use the library `lib/larix`. It is the only place for `unsafe` code outside the kernel, and programs forbid it with `#![forbid(unsafe_code)]`. A handle closes itself when it goes out of scope, a caller can get only one reply, and a handle that was passed on cannot be used any more. The compiler checks all of this. The numbers of the system calls exist in C and in Rust, and an automatic test compares both.

The library also loads programs. The kernel reads the ELF format only for the first program, so the code for it exists twice: in C in the kernel and in Rust in the library. Both treat the file as untrusted.

## Repository layout

Folders are created when they are first needed.

```text
kernel/              common kernel code, C
kernel/arch/x86_64/  CPU-specific code, C and assembly
kernel/boot/         hand-over from the boot loader, C
drivers/             one folder per driver, Rust
services/            files, network, driver supervisor, Rust
lib/                 message and hardware access libraries
interfaces/          descriptions of the messages of each service
programs/            shell and tools
third_party/         ported code with its licences
tests/               automatic tests
tools/               build and helper scripts, and the tool that reads the descriptions
docs/                architecture
docs/decisions/      one file per decision
```

## Decisions

| ID | Decision | Status |
|---|---|---|
| [D1](decisions/D01-design-goals.md) | Design goals | accepted |
| [D2](decisions/D02-kernel-structure.md) | Kernel structure | accepted |
| [D3](decisions/D03-language.md) | Languages | accepted |
| [D4](decisions/D04-cpu-and-portability.md) | CPU and portability | accepted |
| [D5](decisions/D05-boot-method.md) | Boot method | accepted |
| [D6](decisions/D06-memory-management.md) | Memory management | accepted |
| [D7](decisions/D07-scheduling-and-multi-core.md) | Scheduling and multi-core | accepted |
| [D8](decisions/D08-unix-compatibility.md) | Unix compatibility | accepted |
| [D9](decisions/D09-security-model.md) | Security model | accepted |
| [D10](decisions/D10-system-calls-and-messaging.md) | System calls and messaging | accepted |
| [D11](decisions/D11-driver-model.md) | Driver model | accepted |
| [D12](decisions/D12-file-system.md) | File system | accepted |
| [D13](decisions/D13-c-library-and-base-programs.md) | C library and base programs | accepted |
| D14 | Reference machine | open |
| D15 | Updates and packages | open |
| [D16](decisions/D16-desktop.md) | Desktop | accepted |
| [D17](decisions/D17-interrupt-controller.md) | Interrupt controller | accepted |
| [D18](decisions/D18-real-time.md) | Real time | accepted |
| [D19](decisions/D19-device-access.md) | Access to devices | accepted |
| [D20](decisions/D20-interface-descriptions.md) | Descriptions of interfaces | accepted |
| [D21](decisions/D21-pci-devices.md) | PCI devices | accepted |
| [D22](decisions/D22-build-system-and-scripts.md) | Build system and scripts | accepted |
