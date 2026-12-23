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

    // The first round leaves stacks behind that are used again in the second one.
    run_all(info);
    size_t before = pages_available();
    run_all(info);
    kprintf("%zu pages lost\n", before - pages_available());
    kprintf("The system is halted\n");
    arch_halt();
}
