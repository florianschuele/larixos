// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

#include "arch.h"

_Noreturn void arch_halt(void)
{
    // hlt sleeps until the next interrupt. cli blocks normal interrupts, but a
    // non-maskable one can still wake the CPU, so the loop halts it again.
    for (;;) {
        __asm__ volatile("cli; hlt");
    }
}
