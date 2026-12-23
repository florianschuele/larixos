// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// The segment table (GDT). In 64-bit mode, segments no longer divide the
// memory, but the CPU still needs them to know the privilege level. The table
// of the boot loader lies in memory that will be reused, so the kernel brings
// its own.

#include "gdt.h"

#include <stdint.h>

static const uint64_t gdt[] = {
    0,                                    // The first entry is never used.
    [KERNEL_CODE / 8] = 0x00af9b000000ffff, // 64-bit code, kernel only.
    [KERNEL_DATA / 8] = 0x00cf93000000ffff, // Data, kernel only.
};

void gdt_load(void)
{
    const struct __attribute__((packed)) {
        uint16_t last_byte;
        const uint64_t *table;
    } pointer = {sizeof(gdt) - 1, gdt};

    // The CPU keeps using the old segments until they are loaded again. The
    // code segment changes only with a jump, here a far return to label 1.
    __asm__ volatile(
        "lgdt %0\n"
        "pushq %1\n"
        "leaq 1f(%%rip), %%rax\n"
        "pushq %%rax\n"
        "lretq\n"
        "1:\n"
        "movl %2, %%eax\n"
        "movl %%eax, %%ds\n"
        "movl %%eax, %%es\n"
        "movl %%eax, %%fs\n"
        "movl %%eax, %%gs\n"
        "movl %%eax, %%ss\n"
        :
        : "m"(pointer), "i"(KERNEL_CODE), "i"(KERNEL_DATA)
        : "rax", "memory");
}
