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
    MEMORY_FIRMWARE,    // In use by the firmware. Can also contain ACPI tables.
    MEMORY_RESERVED,    // Must not be touched.
};

struct memory_region {
    uint64_t start; // Physical address.
    uint64_t size;  // In bytes.
    enum memory_type type;
};

// A block of memory with 32 bits per pixel, line by line.
struct screen {
    volatile uint32_t *pixels; // NULL if there is no usable screen.
    size_t width;              // Visible pixels per line.
    size_t height;
    size_t stride;             // Pixels from one line to the next.
    unsigned red_shift;        // Position of the 8 bits for each colour.
    unsigned green_shift;
    unsigned blue_shift;
};

// A file that the boot loader has loaded together with the kernel.
struct boot_file {
    const char *name;
    const void *data;
    size_t size;
};

struct boot_info {
    const struct memory_region *memory; // Sorted by start address.
    size_t memory_count;
    struct screen screen;
    // The boot loader maps all memory a second time, starting at this address.
    // Physical address N is at physical_map + N.
    uint64_t physical_map;
    uint64_t kernel;  // Physical address of the kernel, which is in one piece.
    const void *acpi; // Start of the ACPI tables, or NULL.
    const struct boot_file *files; // The first programs.
    size_t file_count;
    // All CPU cores, with the one that runs this code. The others wait in code of
    // the boot loader. start_cpus makes each of them call a function, with a number
    // from 1 on, on a stack of the boot loader. The function never returns.
    size_t cpu_count;
    void (*start_cpus)(void (*entry)(uint64_t number));
};

// The start of the common kernel code. kernel/boot/ calls arch_start() when the
// structure is complete, which leads here.
_Noreturn void kernel_main(const struct boot_info *info);

#endif
