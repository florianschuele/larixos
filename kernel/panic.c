// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

#include "panic.h"

#include "arch.h"
#include "kprintf.h"

_Noreturn void panic(const char *reason)
{
    // Otherwise, other threads could continue before the message is complete.
    arch_block_interrupts();
    arch_cpus_halt();
    kprintf("\nKERNEL PANIC: %s\nThe system is halted\n", reason);
    arch_halt();
}
