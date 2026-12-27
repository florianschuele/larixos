// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

#ifndef LARIX_X86_64_APIC_H
#define LARIX_X86_64_APIC_H

#include <stdint.h>

#include "boot.h"

// Finds the interrupt controllers and turns on the local APIC.
void apic_init(const struct boot_info *info);

// Turns on the local APIC of a further CPU core.
void apic_init_cpu(void);

// The number that the interrupt controllers have for this core.
uint32_t apic_id(void);

// Interrupts another core, or all others, with this number of an interrupt.
void apic_interrupt(uint32_t id, uint32_t vector);
void apic_interrupt_others(uint32_t vector);

// Tells the local APIC that an interrupt was handled. Until then, it holds back
// the next one.
void apic_end_interrupt(void);

// The timer of the local APIC counts down to 0, at a speed that differs between
// machines. Starts it at the largest value, without an interrupt.
void apic_timer_measure(void);

// How far the timer got since apic_timer_measure().
uint32_t apic_timer_passed(void);

// From now on, the timer interrupts each time it has counted down from this
// value.
void apic_timer_repeat(uint32_t count);

#endif
