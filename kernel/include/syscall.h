// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// The interface of the kernel for programs.
//
// A program puts the number of the call into rax and up to three arguments into
// rdi, rsi and rdx, and runs the instruction "syscall". The result is in rax. A
// negative one is an error. rcx and r11 change, all other registers do not.

#ifndef LARIX_SYSCALL_H
#define LARIX_SYSCALL_H

// Also included by assembly code, hence no enum.

// Ends the process. No arguments, no result.
#define SYSCALL_EXIT 0
// Prints text, for finding errors. Arguments: address and length, which can be up
// to SYSCALL_PRINT_LONGEST.
#define SYSCALL_PRINT 1
// Waits for at least this time. Argument: milliseconds.
#define SYSCALL_SLEEP 2

#define SYSCALL_PRINT_LONGEST 256

#define ERROR_UNKNOWN_CALL (-1)
#define ERROR_BAD_ADDRESS (-2) // The program may not access this memory.
#define ERROR_TOO_LARGE (-3)

#ifndef __ASSEMBLER__
#include <stdint.h>

// Runs the system call of the current process and returns its result.
int64_t syscall_run(uint64_t number, uint64_t argument_1, uint64_t argument_2);
#endif

#endif
