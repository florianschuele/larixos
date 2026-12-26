// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// A kernel that runs all test programs twice and checks that nothing is left of
// them. The build links it in place of kernel/main.c.

#include <stddef.h>

#include "arch.h"
#include "boot.h"
#include "kprintf.h"
#include "object.h"
#include "pages.h"
#include "panic.h"
#include "process.h"
#include "program.h"
#include "thread.h"

// More than the first run keeps, and less than one large piece of memory.
enum { MOST_KEPT = 1024 };

static void do_nothing(void *argument)
{
    (void)argument;
}

// The kernel keeps the stacks of ended threads for new ones. Creates more than the
// programs can ever need at the same time, so that none is added later. That would
// look like lost memory.
static void create_stacks(void)
{
    enum { STACKS = 40 };
    for (int i = 0; i < STACKS; i++) {
        if (!thread_create("stack", PRIORITY_NORMAL, do_nothing, NULL)) {
            panic("not enough memory for a thread");
        }
    }
    thread_yield();
}

static void run_all(const struct boot_info *info)
{
    struct process *first = program_start_first(info);
    if (first == NULL) {
        panic("the first program did not start");
    }
    kprintf("The first program returned %ld\n", process_wait(first));
    object_release((struct object *)first);
}

_Noreturn void kernel_main(const struct boot_info *info)
{
    arch_serial_init();
    arch_exceptions_init();
    pages_init(info);
    arch_paging_init(info);
    pages_add_boot_data(info);
    threads_init();
    arch_interrupts_init(info);

    create_stacks();
    size_t at_first = pages_available();
    run_all(info);
    size_t before = pages_available();
    // The first run keeps some pages, for example for the heap. A large amount is
    // lost memory that the second run would not show, because it was all gone before.
    kprintf("The first run has kept %zu pages\n", at_first - before);
    if (at_first - before > MOST_KEPT) {
        kprintf("WRONG RESULT: too many pages are kept\n");
    }
    run_all(info);
    kprintf("%zu pages lost\n", before - pages_available());
    kprintf("The system is halted\n");
    arch_halt();
}
