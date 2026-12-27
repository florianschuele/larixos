// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

#include "lock.h"

#include <stdbool.h>
#include <stdint.h>

#include "arch.h"
#include "panic.h"
#include "thread.h"

// A core takes a number and waits until this number is served. So the cores get
// the lock in the order in which they have asked for it (D18). Interrupts are
// blocked while a core waits and while it holds the lock.
static uint32_t next_number = 1; // The kernel starts with the lock held.
static uint32_t served;

// Only finds mistakes: the number of the core that holds the lock, plus 1, or 0 if
// no core holds it. Other cores can look at it at any time.
static size_t holder = 1;

// For measuring how long interrupts are blocked, in the unit of arch_cycles(). The
// time from the start of the kernel until the first release does not count.
static uint64_t taken_at;
static uint64_t longest;

static void take(void)
{
    uint32_t mine = __atomic_fetch_add(&next_number, 1, __ATOMIC_SEQ_CST);
    while (__atomic_load_n(&served, __ATOMIC_ACQUIRE) != mine) {
        // The core that holds the lock can be waiting for this one.
        arch_cpu_answer();
    }
    __atomic_store_n(&holder, arch_cpu() + 1, __ATOMIC_RELAXED);
    taken_at = arch_cycles();
}

static void release(void)
{
    kernel_check_lock();
    uint64_t cycles = arch_cycles() - taken_at;
    if (cycles > longest && taken_at != 0) {
        longest = cycles;
    }
    __atomic_store_n(&holder, 0, __ATOMIC_RELAXED);
    __atomic_store_n(&served, served + 1, __ATOMIC_RELEASE);
}

void kernel_lock(void)
{
    arch_block_interrupts();
    if (__atomic_load_n(&holder, __ATOMIC_RELAXED) == arch_cpu() + 1) {
        panic("the kernel lock is already held");
    }
    take();
}

void kernel_unlock(void)
{
    thread_check_priority();
    release();
    arch_allow_interrupts();
}

void kernel_pause(void)
{
    kernel_unlock();
    kernel_lock();
}

void kernel_wait_for_interrupt(void)
{
    release();
    arch_wait_for_interrupt();
    take();
}

void kernel_lock_in_interrupt(void)
{
    take();
}

void kernel_unlock_in_interrupt(void)
{
    thread_check_priority();
    release();
}

void kernel_check_lock(void)
{
    if (__atomic_load_n(&holder, __ATOMIC_RELAXED) != arch_cpu() + 1) {
        panic("this needs the kernel lock");
    }
}

uint64_t kernel_longest_hold(void)
{
    uint64_t cycles = longest;
    longest = 0;
    return arch_cycles_to_ns(cycles);
}
