// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// The functions that every CPU-specific part of the kernel provides. Common
// kernel code reaches the CPU only through this file.

#ifndef LARIX_ARCH_H
#define LARIX_ARCH_H

#include <stdint.h>

#include "boot.h"

// Switches to the stack of the kernel and calls kernel_main().
_Noreturn void arch_start(const struct boot_info *info);

// Stops this CPU for good.
_Noreturn void arch_halt(void);

// From here on, errors that the CPU detects lead to a crash report. Before, they
// restart the machine.
void arch_exceptions_init(void);

// Replaces the page tables of the boot loader. From here on, only memory that the
// kernel needs is mapped, each part with as few access rights as possible. Needs
// pages_init().
void arch_paging_init(const struct boot_info *info);

// Finds the interrupt controllers and starts the timer and the keyboard. Needs
// arch_paging_init().
void arch_interrupts_init(const struct boot_info *info);

// Sleeps until an interrupt has been handled. Interrupts are blocked everywhere
// else, so they never interrupt other kernel code.
void arch_wait_for_interrupt(void);

// Time since the timer started. It advances with each interrupt of the timer.
uint64_t arch_uptime_ms(void);

// Returns the next typed character, or 0 if there is none. Temporary, until the
// keyboard driver is a separate process.
char arch_read_key(void);

// Serial port for early messages and crash reports.
void arch_serial_init(void);
void arch_serial_put(char c);

#endif
