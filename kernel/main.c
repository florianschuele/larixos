// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

#include "arch.h"
#include "kprintf.h"

// Entry point of the kernel, named in the linker script. The boot loader jumps
// here with a valid stack and interrupts disabled. There is no caller to
// return to.
_Noreturn void kernel_main(void);

_Noreturn void kernel_main(void)
{
    arch_serial_init();
    kprintf("Larix kernel started\n");

    arch_halt();
}
