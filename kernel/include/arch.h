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

// Creates a stack for a thread and returns its upper end, or NULL if there is not
// enough memory.
void *arch_stack_create(void);
void arch_stack_free(void *stack);

// Prepares a new stack so that switching to it calls a function, which must never
// return. Returns the position to switch to.
void *arch_stack_prepare(void *stack, void (*start)(void));

// Stores the position in the current stack and continues at another one. Returns
// when something switches back.
void arch_stack_switch(void **old, void *new);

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

// Only for the kernel lock, see lock.h. Waiting allows interrupts for as long as
// the CPU sleeps, and returns after one has been handled.
void arch_allow_interrupts(void);
void arch_block_interrupts(void);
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
