// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// The ACPI table that describes the interrupt controllers (MADT).

#ifndef LARIX_X86_64_MADT_H
#define LARIX_X86_64_MADT_H

#include <stdbool.h>
#include <stdint.h>

#include "acpi.h"

enum { ISA_IRQS = 16 };

struct interrupt_controllers {
    uint64_t local_apic; // Physical addresses.
    uint64_t io_apic;

    // Which input of the I/O APIC each of the 16 classic PC interrupts uses.
    struct {
        uint32_t input;
        bool active_low;
        bool level; // Stays active until handled, instead of a short pulse.
    } isa[ISA_IRQS];
};

// Returns false if the table contains no usable I/O APIC.
bool madt_read(const struct acpi_table *madt, struct interrupt_controllers *result);

#endif
