// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

#include "lock.h"

#include <stdbool.h>
#include <stdint.h>

#include "arch.h"
#include "panic.h"
#include "thread.h"

// Only finds mistakes. The actual protection is that interrupts are blocked. The
// flag changes only while they are, so on a single core nothing can come between
// reading and writing it. With several cores, this has to become an atomic
// operation.
static bool held = true;

// For measuring how long interrupts are blocked, in the unit of arch_cycles(). The
// time from the start of the kernel until the first release does not count.
static uint64_t taken_at;
static uint64_t longest;

static void take(void)
{
    if (held) {
        panic("the kernel lock is already held");
    }
    held = true;
    taken_at = arch_cycles();
}

static void release(void)
{
    kernel_check_lock();
    uint64_t cycles = arch_cycles() - taken_at;
    if (cycles > longest && taken_at != 0) {
        longest = cycles;
    }
    held = false;
}

void kernel_lock(void)
{
    arch_block_interrupts();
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
    if (!held) {
        panic("this needs the kernel lock");
    }
}

uint64_t kernel_longest_hold(void)
{
    uint64_t cycles = longest;
    longest = 0;
    return arch_cycles_to_ns(cycles);
}
