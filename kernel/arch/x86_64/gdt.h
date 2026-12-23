// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

#ifndef LARIX_X86_64_GDT_H
#define LARIX_X86_64_GDT_H

// Positions of the segments in the table, in bytes.
enum {
    KERNEL_CODE = 0x08,
    KERNEL_DATA = 0x10,
};

void gdt_load(void);

#endif
