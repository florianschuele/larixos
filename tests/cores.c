// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// A kernel that checks that every CPU core runs threads. The build links it in
// place of kernel/main.c.

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#include "arch.h"
#include "boot.h"
#include "kprintf.h"
#include "lock.h"
#include "pages.h"
#include "panic.h"
#include "syscall.h"
#include "thread.h"

enum { TIME_LIMIT = 20 };

// The cores on which one of the threads has found itself.
static bool seen[ARCH_MOST_CPUS];
static size_t ended;

static size_t seen_count(void)
{
    size_t count = 0;
    for (size_t i = 0; i < ARCH_MOST_CPUS; i++) {
        count += seen[i] ? 1 : 0;
    }
    return count;
}

// Keeps a core busy, as a program does: without the kernel lock, so that the other
// cores can run the other threads at the same time.
static void stay_busy(void *argument)
{
    (void)argument;
    while (seen_count() < arch_cpu_count() && arch_uptime_ns() < TIME_LIMIT * SECOND) {
        seen[arch_cpu()] = true;
        kernel_unlock();
        for (volatile int i = 0; i < 100000; i++) {
        }
        kernel_lock();
    }
    ended++;
}

_Noreturn void kernel_main(const struct boot_info *info)
{
    arch_serial_init();
    arch_exceptions_init();
    pages_init(info);
    arch_paging_init(info);
    arch_cpus_take_over(info);
    pages_add_boot_data(info);
    threads_init();
    arch_interrupts_init(info);
    thread_sleep(MILLISECOND);
    arch_cpus_start();

    // One busy thread for each core. This thread sleeps and needs none.
    size_t count = arch_cpu_count();
    for (size_t i = 0; i < count; i++) {
        if (!thread_create("busy", PRIORITY_NORMAL, stay_busy, NULL)) {
            panic("not enough memory for a thread");
        }
    }
    while (ended < count) {
        thread_sleep(10 * MILLISECOND);
    }
    kprintf("%zu of %zu cores have run threads\n", seen_count(), count);
    kprintf("The system is halted\n");
    arch_cpus_halt();
    arch_halt();
}
