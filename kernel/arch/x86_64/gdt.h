// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

#ifndef LARIX_X86_64_GDT_H
#define LARIX_X86_64_GDT_H

#include <stddef.h>
#include <stdint.h>

// Positions of the segments in the table, in bytes.
enum {
    KERNEL_CODE = 0x08,
    KERNEL_DATA = 0x10,
    TASK_STATE = 0x18, // Takes two entries.
    // For programs. The lowest two bits are the privilege level, 3 being the lowest.
    USER_DATA = 0x28 | 3,
    USER_CODE = 0x30 | 3,
    // The task states of the further CPU cores follow, two entries for each one.
    MORE_TASK_STATES = 0x38,
};

// Number of the emergency stack, for use in an entry of the interrupt table.
enum { EMERGENCY_STACK = 1 };

// Loads the segments and the emergency stack, on the CPU core with this number.
void gdt_load(size_t cpu);

// The number of the core that runs this code. Each one has a task state of its
// own, and the CPU can say which one it uses.
size_t gdt_cpu(void);

// Sets the stack to which this core switches when an interrupt or exception occurs
// in a program.
void gdt_set_kernel_stack(uint64_t stack);

#endif
