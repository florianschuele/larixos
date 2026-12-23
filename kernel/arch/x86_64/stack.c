// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

#include "stack.h"

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#include "arch.h"
#include "boot.h"
#include "pages.h"
#include "paging.h"

__attribute__((aligned(PAGE_SIZE))) struct kernel_stack first_stack;

// The stacks of all other threads are in an own address area, because in the
// permanent mapping of all memory, nothing is unmapped between them.
#define STACK_AREA ((struct kernel_stack *)0xffffffffa0000000)
enum { MAX_STACKS = (512UL << 20) / sizeof(struct kernel_stack) }; // 512 MiB.

static size_t stack_count; // Stacks that have ever been created.

// Stacks of ended threads stay mapped and are used again. Each one holds the
// address of the next in its last bytes.
static void *unused;

static void **link_of(void *stack)
{
    return (void **)stack - 1;
}

_Noreturn void arch_start(const struct boot_info *info)
{
    // The 0 in rbp and the 0 in place of a return address end the stack trace of
    // a crash report.
    __asm__ volatile(
        "movq %0, %%rsp\n"
        "xorl %%ebp, %%ebp\n"
        "pushq $0\n"
        "jmp kernel_main\n"
        :
        : "r"((uintptr_t)first_stack.stack + KERNEL_STACK_SIZE), "D"(info));
    __builtin_unreachable();
}

void *arch_stack_create(void)
{
    if (unused != NULL) {
        void *stack = unused;
        unused = *link_of(stack);
        return stack;
    }

    if (stack_count == MAX_STACKS) {
        return NULL;
    }
    uint64_t physical = pages_allocate(KERNEL_STACK_SIZE / PAGE_SIZE);
    if (physical == 0) {
        return NULL;
    }
    struct kernel_stack *new = &STACK_AREA[stack_count];
    stack_count++;
    map_memory((uintptr_t)new->stack, physical, KERNEL_STACK_SIZE);
    return new->stack + KERNEL_STACK_SIZE;
}

void arch_stack_free(void *stack)
{
    *link_of(stack) = unused;
    unused = stack;
}

void *arch_stack_prepare(void *stack, void (*start)(void))
{
    // What arch_stack_switch() expects: six registers and the address to
    // continue at. The 0 above it ends the stack trace of a crash report.
    enum { REGISTERS = 6 };
    uint64_t *position = (uint64_t *)stack;
    *--position = 0;
    *--position = (uintptr_t)start;
    for (int i = 0; i < REGISTERS; i++) {
        *--position = 0;
    }
    return position;
}

bool stack_guard_contains(uint64_t address)
{
    uint64_t first = (uintptr_t)first_stack.guard;
    if (address >= first && address < first + PAGE_SIZE) {
        return true;
    }
    uint64_t area = (uintptr_t)STACK_AREA;
    return address >= area && address < (uintptr_t)&STACK_AREA[stack_count] &&
           (address - area) % sizeof(struct kernel_stack) < PAGE_SIZE;
}
