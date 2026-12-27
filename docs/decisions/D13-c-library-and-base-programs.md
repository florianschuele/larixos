# D13: C library and base programs

**Date:** 2026-12-26
**Status:** accepted

## Question

Which C library do programs use to reach the system, and where do the shell and the basic tools come from?

## Options considered

**Library**

| Option | For | Against |
|---|---|---|
| **Port musl** (C, MIT) | The most complete and best tested. Most software compiles against it | It expects the system calls of Linux and `fork` everywhere. Each of them has to be replaced by messages to our services (D8, D12), and the changes have to follow every new version |
| **Use mlibc** (C++, MIT) | Made for new systems: everything that depends on the system is in one place. Does not need `fork` | Less mature. Brings C++ and another build system |
| **Port relibc** (Rust, MIT) | No ported C (D3). Made for Redox, where files are services too | Closely tied to Redox. The least used of the three |
| **An own small library** | Every line is understood. Fits handles and messages directly. Only as large as the programs need | Existing software compiles only as far as the library goes |

**Base programs**

| Option | For | Against |
|---|---|---|
| **Port toybox** (0BSD) | About 200 real Unix tools and a shell at once | Needs a nearly complete C library. Many tools and the shell use `fork` |
| **An own shell and a few tools** | Built around starting programs with handles and pipes from the beginning. Teaches why Unix looks the way it does | Only a handful of tools. Scripts for other shells do not run |

## Decision

1. The C library is our own, small, and written in Rust, as relibc is. It grows as the programs need it.
2. It has two layers. The lower one is the Rust library that drivers and services use already, extended by what Unix programs expect: files, pipes, starting programs, arguments. The upper one is a thin interface for C on top of it, with the usual names and header files.
3. The shell and the basic tools are our own and written in Rust. They use the lower layer directly, so all programs reach the system through the same concepts and interfaces.

Five additions for phase 7 (2026-12-26):

4. A program finds its standard input, output and errors as handles at fixed places, and its arguments in a page of memory that the starter maps. The fourth place is the file service, which a program needs to open files by their path, and the fifth one is the pipe service. The other choice was that a program asks its starter with a message.
5. The terminal is a console service of its own. It takes the keys from the keyboard driver and writes to the screen, and offers the requests for reading and writing that files and pipes have. A program then cannot tell a terminal from a file. The other choice was to keep printing in the kernel and to let the shell read the keyboard.
6. The shell finds programs on the disk, in `/bin`. The other choice was the files of the boot loader.
7. Ctrl+C: the console tells the shell, and the shell ends the program that it has started. A program cannot catch this or clean up first. The other choices were a message to the program itself, or Unix signals in the kernel.
8. The current directory of a program is a text that the library keeps and puts in front of paths that do not start with a slash. A new program gets it from its starter, in the page with the arguments. The other choice was a handle for an open directory, relative to which the file service opens paths. That one protects: a program with such a handle reaches nothing above it. It can follow later, to confine programs.

9. The printf family starts in one C file of our own, `lib/c/variadic.c`, which only takes the arguments apart. Rust does the formatting. This is the one exception to the rule that our own C is in the kernel only (D3). The other choice was an unfinished feature of the Rust compiler, which would have meant another compiler for all drivers and services (2026-12-26).

10. The console edits the line that is being typed and keeps the lines before it, for every program that reads lines. The other choice was that the shell takes single keys and draws its line by itself, as shells on Unix do (2026-12-27).

## Why

- Learning is the first goal of the project, and phase 7 needs little: a shell, pipes, sending output into a file, and a few tools.
- One language outside the kernel. No ported C is added to the list of exceptions (D3).
- The kernel has no `fork`, and files and pipes are services (D8, D12). A ported library would have to be bent around both. Our own starts from them.
- With an interface for C, existing software can be compiled as soon as the library offers what it uses. The way to ported programs stays open without a second library.
- The decision can be changed. A ported C library can replace this one, because C programs only see the standard functions.

## What this makes harder

- Existing software compiles only as far as the library goes. Every missing function has to be written, and an editor or a compiler needs many of them.
- Formatted output, memory for programs and texts have to be right in our own code, where a ported library has years of testing.
- The interface for C works with raw pointers. It needs `unsafe` Rust, which is allowed only in listed modules (D3), and it has to be tested with programs in C.
- The header files for C have to match the Rust code exactly.
- Without Unix signals from a ported library, the system needs its own way to stop a program with Ctrl+C. This is decided in phase 7.

## Reconsider if

- Ported programs need much more than the library has. Then a port of mlibc or relibc costs less than writing the rest.
