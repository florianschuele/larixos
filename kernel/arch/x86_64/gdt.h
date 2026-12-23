// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

#ifndef LARIX_X86_64_GDT_H
#define LARIX_X86_64_GDT_H

// Positions of the segments in the table, in bytes.
enum {
    KERNEL_CODE = 0x08,
    KERNEL_DATA = 0x10,
    TASK_STATE = 0x18, // Takes two entries.
};

// Number of the emergency stack, for use in an entry of the interrupt table.
enum { EMERGENCY_STACK = 1 };

// Loads the segments and the emergency stack.
void gdt_load(void);

#endif
