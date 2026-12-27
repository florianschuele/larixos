// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// The further CPU cores of the machine. The boot loader has started them and keeps
// them waiting. The kernel takes them over early, lets them wait until it is ready,
// and then each one runs threads like the first one.
//
// Cores talk to each other with interrupts: one to make a core look for a more
// urgent thread, one to make all others forget what they remember about addresses,
// and one to stop them.

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#include "apic.h"
#include "arch.h"
#include "boot.h"
#include "gdt.h"
#include "interrupt.h"
#include "kprintf.h"
#include "lock.h"
#include "paging.h"
#include "panic.h"
#include "thread.h"
#include "timer.h"

enum { STACK_SIZE = 16384 };

// A core runs on this stack from its first step in the kernel on, and whenever it
// has nothing to do. The stack that the boot loader has given it is in memory that
// the kernel uses for other things later.
__attribute__((aligned(16)))
static uint8_t stacks[ARCH_MOST_CPUS][STACK_SIZE];

static size_t count = 1;         // Cores that run threads, or will.
static size_t arrived;           // Further cores that have left the boot loader.
static bool started;             // They may go on.
static uint32_t ids[ARCH_MOST_CPUS]; // As the interrupt controllers know each core.
static bool running[ARCH_MOST_CPUS];
// Set for a core that has to forget what it remembers about addresses.
static bool forget[ARCH_MOST_CPUS];

static void relax(void)
{
    __asm__ volatile("pause");
}

size_t arch_cpu(void)
{
    return gdt_cpu();
}

size_t arch_cpu_count(void)
{
    return count;
}

// The second step of a further core, on its own stack and with the tables of the
// kernel.
static _Noreturn void run(uint64_t number)
{
    __atomic_add_fetch(&arrived, 1, __ATOMIC_SEQ_CST);
    // A core for which there is no room stays halted.
    if (number >= ARCH_MOST_CPUS) {
        arch_halt();
    }
    while (!__atomic_load_n(&started, __ATOMIC_SEQ_CST)) {
        relax();
    }
    interrupt_init_cpu(number);
    paging_init_cpu();
    apic_init_cpu();
    ids[number] = apic_id();
    __atomic_store_n(&running[number], true, __ATOMIC_SEQ_CST);

    // From here on, it is a thread like every other one: the one that runs when
    // this core has nothing else to do.
    kernel_lock_in_interrupt();
    thread_join();
    timer_init_cpu();
    for (;;) {
        kernel_wait_for_interrupt();
    }
}

// The first step of a further core, still on the stack and with the tables of the
// boot loader. Both are in memory that will be used for other things.
static void arrive(uint64_t number)
{
    uint64_t stack = (uintptr_t)stacks[number < ARCH_MOST_CPUS ? number : 0] + STACK_SIZE;
    // A core without room never uses its stack again, so it can share one.
    __asm__ volatile(
        "movq %0, %%cr3\n"
        "movq %1, %%rsp\n"
        "xorl %%ebp, %%ebp\n"
        "pushq $0\n"
        "jmp *%2\n"
        :
        : "r"(paging_kernel_space()), "r"(stack), "r"(run), "D"(number));
    __builtin_unreachable();
}

void arch_cpus_take_over(const struct boot_info *info)
{
    if (info->cpu_count <= 1 || info->start_cpus == NULL) {
        return;
    }
    count = info->cpu_count < ARCH_MOST_CPUS ? info->cpu_count : ARCH_MOST_CPUS;
    info->start_cpus(arrive);
    // All of them have to be out of the code of the boot loader before its memory
    // is used for other things.
    enum { MOST_TRIES = 1000 * 1000 * 1000 };
    for (int tries = 0; __atomic_load_n(&arrived, __ATOMIC_SEQ_CST) != info->cpu_count - 1;
         tries++) {
        if (tries == MOST_TRIES) {
            panic("a CPU core does not start");
        }
        relax();
    }
}

void arch_cpus_start(void)
{
    ids[0] = apic_id();
    running[0] = true;
    __atomic_store_n(&started, true, __ATOMIC_SEQ_CST);
    if (count > 1) {
        kprintf("CPU cores: %zu\n", count);
    }
}

void arch_cpu_wake(size_t cpu)
{
    if (cpu != arch_cpu() && __atomic_load_n(&running[cpu], __ATOMIC_SEQ_CST)) {
        apic_interrupt(ids[cpu], WAKE_VECTOR);
    }
}

void arch_cpu_answer(void)
{
    size_t cpu = arch_cpu();
    if (__atomic_load_n(&forget[cpu], __ATOMIC_SEQ_CST)) {
        paging_forget();
        __atomic_store_n(&forget[cpu], false, __ATOMIC_SEQ_CST);
    }
    relax();
}

void arch_cpus_forget_addresses(void)
{
    size_t self = arch_cpu();
    bool others = false;
    for (size_t cpu = 0; cpu < count; cpu++) {
        if (cpu != self && __atomic_load_n(&running[cpu], __ATOMIC_SEQ_CST)) {
            __atomic_store_n(&forget[cpu], true, __ATOMIC_SEQ_CST);
            others = true;
        }
    }
    if (!others) {
        return;
    }
    // A core that runs a program or sleeps takes the interrupt at once. One that
    // waits for the kernel lock, which this core holds, cannot be interrupted, and
    // looks at its mark while it waits.
    apic_interrupt_others(FORGET_VECTOR);
    for (size_t cpu = 0; cpu < count; cpu++) {
        while (__atomic_load_n(&forget[cpu], __ATOMIC_SEQ_CST)) {
            relax();
        }
    }
}

void arch_cpus_halt(void)
{
    if (count > 1 && __atomic_load_n(&started, __ATOMIC_SEQ_CST)) {
        apic_interrupt_others(HALT_VECTOR);
    }
}
