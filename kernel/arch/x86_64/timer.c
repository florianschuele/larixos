// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// Two timers work together. The one in the local APIC interrupts regularly, but
// its speed is unknown. The ACPI timer cannot interrupt usefully, but it counts
// at the same, exact speed on every PC. So it measures the first one at start-up
// and is the only source for the time.

#include "timer.h"

#include <stddef.h>
#include <stdint.h>

#include "acpi.h"
#include "apic.h"
#include "arch.h"
#include "boot.h"
#include "fadt.h"
#include "io.h"
#include "kprintf.h"
#include "panic.h"
#include "syscall.h"

enum {
    INTERRUPTS_PER_SECOND = 100,
    ACPI_TIMER_FREQUENCY = 3579545, // Counts per second.
    // Some machines have 32 bits, but 24 always work. They start again at 0
    // after 4.6 seconds.
    ACPI_TIMER_MASK = 0xffffff,
};

static uint16_t acpi_timer_port;
static uint64_t cycles_per_interval; // Between two interrupts.
static uint32_t interval_count; // How far the APIC timer counts between two.
static uint32_t last_count;
static uint64_t total_count; // Since the start, never starts again at 0.

static uint32_t acpi_timer_since(uint32_t start)
{
    return (inl(acpi_timer_port) - start) & ACPI_TIMER_MASK;
}

// Returns how far the APIC timer counts between two interrupts, and how far the
// cycle counter of the CPU gets in that time.
static uint32_t measure_once(uint64_t *cycles)
{
    enum { MAX_TRIES = 10 * 1000 * 1000 };
    apic_timer_measure();
    uint64_t first_cycle = arch_cycles();
    uint32_t start = inl(acpi_timer_port);
    int tries = 0;
    while (acpi_timer_since(start) < ACPI_TIMER_FREQUENCY / INTERRUPTS_PER_SECOND) {
        if (++tries == MAX_TRIES) {
            panic("the ACPI timer does not run");
        }
    }
    *cycles = arch_cycles() - first_cycle;
    return apic_timer_passed();
}

// A virtual machine can lose the CPU for a moment. That only ever makes a
// result too large, so the smallest one is the best.
//
// The cycle counter of a virtual CPU can also stand still for a moment. Such a
// measurement counts for nothing, and a few more are made. A counter that never
// runs gets the value 1: the times that are measured with it then mean nothing,
// but nothing divides by zero.
static uint32_t measure(void)
{
    enum { MEASUREMENTS = 3, MOST_MEASUREMENTS = 10 };
    uint32_t smallest = UINT32_MAX;
    cycles_per_interval = 0;
    for (int i = 0; i < MOST_MEASUREMENTS && (i < MEASUREMENTS || cycles_per_interval == 0);
         i++) {
        uint64_t cycles;
        uint32_t count = measure_once(&cycles);
        if (count < smallest) {
            smallest = count;
        }
        if (cycles != 0 && (cycles_per_interval == 0 || cycles < cycles_per_interval)) {
            cycles_per_interval = cycles;
        }
    }
    if (cycles_per_interval == 0) {
        kprintf("The cycle counter of the CPU does not run, so short times are not measured\n");
        cycles_per_interval = 1;
    }
    return smallest;
}

void timer_init(const struct boot_info *info)
{
    const struct acpi_table *fadt = acpi_find(info, "FACP");
    if (fadt == NULL || !fadt_timer_port(fadt, &acpi_timer_port)) {
        panic("the firmware describes no ACPI timer");
    }

    uint32_t count = measure();
    uint32_t khz = count / (1000 / INTERRUPTS_PER_SECOND);
    kprintf("Timer: %u MHz, %d interrupts per second\n", (khz + 500) / 1000,
            INTERRUPTS_PER_SECOND);

    last_count = inl(acpi_timer_port);
    interval_count = count;
    apic_timer_repeat(count);
}

// The timers of all cores of a machine count at the same speed.
void timer_init_cpu(void)
{
    apic_timer_repeat(interval_count);
}

void timer_interrupt(void)
{
    // Adding up what really passed keeps the time exact, even if the kernel was
    // busy and missed some interrupts.
    uint32_t passed = acpi_timer_since(last_count);
    total_count += passed;
    last_count += passed;
}

uint64_t arch_uptime_ns(void)
{
    uint64_t count = total_count + acpi_timer_since(last_count);
    // In two parts, because the whole number would become too large after 86 minutes.
    uint64_t seconds = count / ACPI_TIMER_FREQUENCY;
    uint64_t rest = count % ACPI_TIMER_FREQUENCY;
    return seconds * SECOND + rest * SECOND / ACPI_TIMER_FREQUENCY;
}

uint64_t arch_cycles(void)
{
    uint32_t low;
    uint32_t high;
    __asm__ volatile("rdtsc" : "=a"(low), "=d"(high));
    return (uint64_t)high << 32 | low;
}

uint64_t arch_cycles_to_ns(uint64_t cycles)
{
    return cycles * (SECOND / INTERRUPTS_PER_SECOND) / cycles_per_interval;
}
