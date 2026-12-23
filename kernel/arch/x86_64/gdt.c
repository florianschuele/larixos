// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// The segment table (GDT). In 64-bit mode, segments no longer divide the
// memory, but the CPU still needs them to know the privilege level. The table
// of the boot loader lies in memory that will be reused, so the kernel brings
// its own.
//
// The table also points to the task state segment (TSS). It lists stacks to which
// the CPU can switch by itself when an exception occurs.

#include "gdt.h"

#include <stdint.h>

enum { EMERGENCY_STACK_SIZE = 8192 };

__attribute__((aligned(16)))
static uint8_t emergency_stack[EMERGENCY_STACK_SIZE];

static struct __attribute__((packed)) {
    uint32_t reserved_0;
    uint64_t privilege_stacks[3];
    uint64_t reserved_1;
    uint64_t stacks[7]; // Stack number N is entry N - 1.
    uint64_t reserved_2;
    uint16_t reserved_3;
    uint16_t port_rights;
} tss;
_Static_assert(sizeof(tss) == 104, "wrong size of the TSS");

// Not constant: the CPU marks the TSS as busy in its entry.
static uint64_t gdt[] = {
    0,                                    // The first entry is never used.
    [KERNEL_CODE / 8] = 0x00af9b000000ffff, // 64-bit code, kernel only.
    [KERNEL_DATA / 8] = 0x00cf93000000ffff, // Data, kernel only.
    [TASK_STATE / 8] = 0,                 // Filled in by gdt_load().
    [TASK_STATE / 8 + 1] = 0,
    [USER_DATA / 8] = 0x00cff3000000ffff,   // Data, for programs.
    [USER_CODE / 8] = 0x00affb000000ffff,   // 64-bit code, for programs.
};

static void prepare_tss(void)
{
    // A stack grows downwards, so it starts at its end.
    tss.stacks[EMERGENCY_STACK - 1] = (uintptr_t)emergency_stack + EMERGENCY_STACK_SIZE;
    tss.port_rights = sizeof(tss); // No table of port rights.

    // The entry splits the address and the size into several parts.
    enum { PRESENT_TSS = 0x89 };
    uint64_t address = (uintptr_t)&tss;
    uint64_t last_byte = sizeof(tss) - 1;
    gdt[TASK_STATE / 8] = last_byte | (address & 0xffffff) << 16 |
                          (uint64_t)PRESENT_TSS << 40 | (address >> 24 & 0xff) << 56;
    gdt[TASK_STATE / 8 + 1] = address >> 32;
}

void gdt_load(void)
{
    prepare_tss();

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
        "movl %3, %%eax\n"
        "ltr %%ax\n"
        :
        : "m"(pointer), "i"(KERNEL_CODE), "i"(KERNEL_DATA), "i"(TASK_STATE)
        : "rax", "memory");
}

void gdt_set_kernel_stack(uint64_t stack)
{
    tss.privilege_stacks[0] = stack;
}
