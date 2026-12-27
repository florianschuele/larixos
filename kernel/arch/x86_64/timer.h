// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

#ifndef LARIX_X86_64_TIMER_H
#define LARIX_X86_64_TIMER_H

#include "boot.h"

// Starts regular interrupts. Needs the local APIC.
void timer_init(const struct boot_info *info);

// Starts the same interrupts on a further CPU core.
void timer_init_cpu(void);

// Called for each of them.
void timer_interrupt(void);

#endif
