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

#include <stddef.h>
#include <stdint.h>

#include "arch.h"

enum { EMERGENCY_STACK_SIZE = 8192 };

// Each CPU core has its own task state and its own emergency stack.
__attribute__((aligned(16)))
static uint8_t emergency_stacks[ARCH_MOST_CPUS][EMERGENCY_STACK_SIZE];

static struct __attribute__((packed)) task_state {
    uint32_t reserved_0;
    uint64_t privilege_stacks[3];
    uint64_t reserved_1;
    uint64_t stacks[7]; // Stack number N is entry N - 1.
    uint64_t reserved_2;
    uint16_t reserved_3;
    uint16_t port_rights;
} task_states[ARCH_MOST_CPUS];
_Static_assert(sizeof(struct task_state) == 104, "wrong size of the TSS");

// Not constant: the CPU marks a TSS as busy in its entry.
static uint64_t gdt[MORE_TASK_STATES / 8 + 2 * (ARCH_MOST_CPUS - 1)] = {
    0,                                    // The first entry is never used.
    [KERNEL_CODE / 8] = 0x00af9b000000ffff, // 64-bit code, kernel only.
    [KERNEL_DATA / 8] = 0x00cf93000000ffff, // Data, kernel only.
    [TASK_STATE / 8] = 0,                 // Filled in by gdt_load().
    [TASK_STATE / 8 + 1] = 0,
    [USER_DATA / 8] = 0x00cff3000000ffff,   // Data, for programs.
    [USER_CODE / 8] = 0x00affb000000ffff,   // 64-bit code, for programs.
};

// Where the task state of a core is in the table, in bytes.
static uint16_t selector_of(size_t cpu)
{
    return (uint16_t)(cpu == 0 ? TASK_STATE : MORE_TASK_STATES + 16 * (cpu - 1));
}

static void prepare_tss(size_t cpu)
{
    struct task_state *tss = &task_states[cpu];
    // A stack grows downwards, so it starts at its end.
    tss->stacks[EMERGENCY_STACK - 1] = (uintptr_t)emergency_stacks[cpu] + EMERGENCY_STACK_SIZE;
    tss->port_rights = sizeof(*tss); // No table of port rights.

    // The entry splits the address and the size into several parts.
    enum { PRESENT_TSS = 0x89 };
    uint64_t address = (uintptr_t)tss;
    uint64_t last_byte = sizeof(*tss) - 1;
    size_t entry = selector_of(cpu) / 8;
    gdt[entry] = last_byte | (address & 0xffffff) << 16 | (uint64_t)PRESENT_TSS << 40 |
                 (address >> 24 & 0xff) << 56;
    gdt[entry + 1] = address >> 32;
}

void gdt_load(size_t cpu)
{
    prepare_tss(cpu);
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
        "ltr %w3\n"
        :
        : "m"(pointer), "i"(KERNEL_CODE), "i"(KERNEL_DATA), "r"(selector_of(cpu))
        : "rax", "memory");
}

size_t gdt_cpu(void)
{
    uint16_t selector;
    __asm__ volatile("str %0" : "=r"(selector));
    // Before a core has loaded its task state, it counts as the first one.
    if (selector < MORE_TASK_STATES || selector >= sizeof(gdt)) {
        return 0;
    }
    return (size_t)(selector - MORE_TASK_STATES) / 16 + 1;
}

void gdt_set_kernel_stack(uint64_t stack)
{
    task_states[gdt_cpu()].privilege_stacks[0] = stack;
}
