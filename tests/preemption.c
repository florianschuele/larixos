// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// A kernel with threads that never give up the CPU. The build links it in place
// of kernel/main.c.

#include <stddef.h>
#include <stdint.h>

#include "arch.h"
#include "boot.h"
#include "kprintf.h"
#include "lock.h"
#include "pages.h"
#include "panic.h"
#include "thread.h"

enum { GREEDY = 5, MILLISECONDS = 1500 };

static volatile uint64_t rounds[GREEDY];
static volatile uint64_t changed; // Registers with a wrong value.
static volatile uint64_t low_rounds;

#define ALL_REGISTERS "rax, rbx, rcx, rdx, rsi, rdi, r8, r9, r10, r11, r12, r13, r14, r15"

// Fills the registers with values that only this thread uses, keeps the CPU busy
// for a while and compares. Interrupts can occur at every instruction.
static uint64_t keep_busy(uint64_t value)
{
    uint64_t wrong = 0;
    uint64_t repeat = 100000;
    __asm__ volatile(
        ".set offset, 0\n"
        ".irp name, " ALL_REGISTERS "\n"
        "    movq %2, %%\\name\n"
        "    addq $offset, %%\\name\n"
        "    .set offset, offset + 1\n"
        ".endr\n"
        "1:  decq %1\n"
        "    jnz 1b\n"
        ".set offset, 0\n"
        ".irp name, " ALL_REGISTERS "\n"
        "    subq $offset, %%\\name\n"
        "    cmpq %2, %%\\name\n"
        "    je 2f\n"
        "    incq %0\n"
        "2:\n"
        "    .set offset, offset + 1\n"
        ".endr\n"
        : "+m"(wrong), "+m"(repeat)
        : "m"(value)
        : "rax", "rbx", "rcx", "rdx", "rsi", "rdi", "r8", "r9", "r10", "r11", "r12",
          "r13", "r14", "r15", "cc");
    return wrong;
}

static _Noreturn void greedy(void *argument)
{
    size_t number = (uintptr_t)argument;
    kernel_unlock();
    for (;;) {
        uint64_t wrong = keep_busy((number + 1) * 0x0123456789abcdef);
        if (wrong != 0) {
            kernel_lock();
            changed += wrong;
            kernel_unlock();
        }
        rounds[number]++;
    }
}

static _Noreturn void low(void *argument)
{
    (void)argument;
    kernel_unlock();
    for (;;) {
        low_rounds++;
    }
}

static void create(const char *name, unsigned priority, thread_function *function,
                   uintptr_t argument)
{
    if (!thread_create(name, priority, function, (void *)argument)) {
        panic("not enough memory for a thread");
    }
}

_Noreturn void kernel_main(const struct boot_info *info)
{
    arch_serial_init();
    arch_exceptions_init();
    pages_init(info);
    arch_paging_init(info);
    pages_add_boot_data(info);
    arch_interrupts_init(info);

    create("low", PRIORITY_LOW, low, 0);
    for (size_t i = 0; i < GREEDY; i++) {
        create("greedy", PRIORITY_NORMAL, greedy, i);
    }
    while (arch_uptime_ms() < MILLISECONDS) {
        kernel_wait_for_interrupt();
    }

    uint64_t least = UINT64_MAX;
    uint64_t most = 0;
    for (size_t i = 0; i < GREEDY; i++) {
        kprintf("Thread %zu: %lu rounds\n", i, rounds[i]);
        least = rounds[i] < least ? rounds[i] : least;
        most = rounds[i] > most ? rounds[i] : most;
    }
    kprintf("The CPU was shared %s\n", least > 0 && most < 2 * least ? "fairly" : "badly");
    kprintf("%lu registers changed\n", changed);
    kprintf("Low priority: %lu rounds\n", low_rounds);
    kprintf("The system is halted\n");
    arch_halt();
}
