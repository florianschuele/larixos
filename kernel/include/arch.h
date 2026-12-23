// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// The functions that every CPU-specific part of the kernel provides. Common
// kernel code reaches the CPU only through this file.

#ifndef LARIX_ARCH_H
#define LARIX_ARCH_H

#include "boot.h"

// Stops this CPU for good.
_Noreturn void arch_halt(void);

// From here on, errors that the CPU detects lead to a crash report. Before, they
// restart the machine.
void arch_exceptions_init(void);

// Finds the interrupt controllers.
void arch_interrupts_init(const struct boot_info *info);

// Serial port for early messages and crash reports.
void arch_serial_init(void);
void arch_serial_put(char c);

#endif
