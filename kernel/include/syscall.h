// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// The interface of the kernel for programs.
//
// A program puts the number of the call into rax and up to four arguments into
// rdi, rsi, rdx and r10, and runs the instruction "syscall". The result is in rax.
// A negative one is an error. rcx and r11 change, all other registers do not.
//
// Programs refer to processes and memory by numbers, called handles. Each process
// has its own table of handles. An entry says what the number stands for and what
// the process may do with it. A program can use only what is in its table.

#ifndef LARIX_SYSCALL_H
#define LARIX_SYSCALL_H

#include <stdint.h>

// Stands for the calling process itself. It is always there.
enum { HANDLE_SELF = 0 };

// What a handle allows.
enum {
    RIGHT_READ = 1 << 0,    // Map memory for reading.
    RIGHT_WRITE = 1 << 1,   // Map memory for writing.
    RIGHT_EXECUTE = 1 << 2, // Map memory to run code in it.
    RIGHT_CONTROL = 1 << 3, // Prepare and start a process, and wait for its end.
    RIGHT_GIVE = 1 << 4,    // Give the handle to other processes.
};

// How memory can be mapped. Writing and running code at once is not possible.
enum memory_rights {
    MEMORY_READ,
    MEMORY_WRITE, // Includes reading.
    MEMORY_EXECUTE, // Includes reading.
};

enum {
    // Ends the process. Argument: a result from 0 to 255 for whoever waits for it.
    SYSCALL_EXIT,

    // Prints text, for finding errors. Arguments: address, length. Temporary, until
    // programs can send messages to a service for the screen.
    SYSCALL_PRINT,

    // Waits for at least this time. Argument: milliseconds.
    SYSCALL_SLEEP,

    // Removes a handle from the table. The object itself disappears when nothing
    // uses it any more. Argument: handle.
    SYSCALL_CLOSE,

    // Creates memory that contains only zeros. Argument: size in bytes, which is
    // rounded up to whole pages. Returns a handle with all rights.
    SYSCALL_MEMORY_CREATE,

    // Makes memory accessible in a process. Arguments: process, memory, address,
    // enum memory_rights. The address must be the start of a page.
    SYSCALL_MEMORY_MAP,

    // Undoes this. Arguments: process, address.
    SYSCALL_MEMORY_UNMAP,

    // Creates an empty process. Arguments: address and length of its name. Returns a
    // handle with all rights.
    SYSCALL_PROCESS_CREATE,

    // Copies a handle into the table of another process. Arguments: process, handle,
    // rights, which can only be fewer than the handle has. Returns the number in the
    // other table. As long as a process has not started, it cannot get handles of
    // processes that have not started either.
    SYSCALL_PROCESS_GIVE,

    // Starts a process. Arguments: process, address of the first instruction, stack,
    // and any value, which the program finds in rdi.
    SYSCALL_PROCESS_START,

    // Waits until a process has ended. Argument: process. Returns its result, or
    // PROCESS_CRASHED.
    SYSCALL_PROCESS_WAIT,
};

enum { PROCESS_CRASHED = 256 };

enum {
    LONGEST_PRINT = 256,
    LONGEST_NAME = 31,
    LARGEST_MEMORY = 16 * 1024 * 1024,
    MOST_HANDLES = 64, // Including HANDLE_SELF.
};

enum {
    ERROR_UNKNOWN_CALL = -1,
    ERROR_BAD_ADDRESS = -2,  // The process has no access there, or it is in use.
    ERROR_BAD_ARGUMENT = -3, // Too large, or impossible for another reason.
    ERROR_BAD_HANDLE = -4,   // Not in the table, or for another kind of object.
    ERROR_NO_RIGHT = -5,     // The handle does not allow this.
    ERROR_NO_MEMORY = -6,
    ERROR_TABLE_FULL = -7,
    ERROR_WRONG_STATE = -8, // The process has already started, or not yet.
};

// The kernel starts only the first program. It finds this list at the address in
// rdi, with all other files that the boot loader has loaded.
enum { MOST_FILES = 16 };
struct file_list {
    uint64_t count;
    struct {
        char name[LONGEST_NAME + 1];
        uint64_t size;
        uint64_t memory; // A handle that allows reading and giving.
    } files[MOST_FILES];
};

#endif
