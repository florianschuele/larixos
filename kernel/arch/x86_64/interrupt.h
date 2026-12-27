// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

#ifndef LARIX_X86_64_INTERRUPT_H
#define LARIX_X86_64_INTERRUPT_H

#include <stddef.h>
#include <stdint.h>

// Every exception and interrupt has a number, called vector. The CPU uses the
// first 32 for exceptions, the rest is free for interrupts.
enum {
    EXCEPTIONS = 32,
    TIMER_VECTOR = 32,
    // What CPU cores send to each other, see cpus.c.
    WAKE_VECTOR = 33,
    FORGET_VECTOR = 34,
    HALT_VECTOR = 35,
    SPURIOUS_VECTOR = 47, // On old CPUs, the last four bits must be ones.
    DEVICE_VECTOR = 48,   // The first of 32, one for each line that programs can use.
    VECTORS = 80,         // As in interrupt_stubs.S.
    SYSCALL_VECTOR = 80,  // Not a real one, only marks system calls.
};

// What interrupt_stubs.S leaves on the stack, lowest address first.
struct registers {
    uint64_t r15, r14, r13, r12, r11, r10, r9, r8;
    uint64_t rbp, rdi, rsi, rdx, rcx, rbx, rax;
    uint64_t number, error_code;
    uint64_t rip, cs, rflags, rsp, ss;
};

// Prints a crash report. If the kernel itself is the cause, it stops the system.
// Otherwise it returns, and the caller ends the program.
void exception_report(const struct registers *r);

// Prepares a further CPU core for exceptions, interrupts and system calls.
void interrupt_init_cpu(size_t cpu);

#endif
