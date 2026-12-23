// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// What the kernel needs to know at start-up. The code in kernel/boot/ fills in
// this structure, so the rest of the kernel does not depend on a certain boot
// loader.

#ifndef LARIX_BOOT_H
#define LARIX_BOOT_H

#include <stddef.h>
#include <stdint.h>

enum memory_type {
    MEMORY_FREE,
    MEMORY_BOOT_DATA,   // Left by the boot loader. Free once no longer needed.
    MEMORY_KERNEL,      // The kernel and files loaded with it.
    MEMORY_SCREEN,
    MEMORY_ACPI_TABLES, // Hardware description. Free once it has been read.
    MEMORY_RESERVED,    // Must not be touched.
};

struct memory_region {
    uint64_t start; // Physical address.
    uint64_t size;  // In bytes.
    enum memory_type type;
};

struct boot_info {
    const struct memory_region *memory; // Sorted by start address.
    size_t memory_count;
};

// The start of the common kernel code. kernel/boot/ calls it when the
// structure is complete.
_Noreturn void kernel_main(const struct boot_info *info);

#endif
