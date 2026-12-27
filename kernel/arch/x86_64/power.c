// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// Switches the machine off, in the way that its firmware describes in the ACPI
// tables: a value that stands for "off" is written to one or two ports.

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#include "acpi.h"
#include "arch.h"
#include "boot.h"
#include "fadt.h"
#include "kprintf.h"
#include "syscall.h"

enum {
    VALUE_SHIFT = 10,   // Where the value is in what is written.
    GO_TO_SLEEP = 1 << 13, // Makes the machine take the value now.
    PORT_SIZE = 2,
};

static uint16_t ports[2];
static uint8_t off_values[2];
static bool known;

void arch_power_init(const struct boot_info *info)
{
    const struct acpi_table *fadt = acpi_find(info, "FACP");
    uint64_t address = 0;
    if (fadt == NULL || !fadt_power(fadt, &ports[0], &ports[1], &address)) {
        return;
    }
    const struct acpi_table *dsdt = acpi_table_at(info, address, "DSDT");
    if (dsdt == NULL) {
        return;
    }
    const uint8_t *code = (const uint8_t *)(dsdt + 1);
    known = fadt_off_values(code, dsdt->length - sizeof(*dsdt), &off_values[0], &off_values[1]);
}

_Noreturn void arch_power_off(void)
{
    if (known) {
        kprintf("The system is switched off\n");
        for (int i = 0; i < 2; i++) {
            if (ports[i] != 0) {
                uint32_t value = (uint32_t)off_values[i] << VALUE_SHIFT | GO_TO_SLEEP;
                arch_port_write(ports[i], PORT_SIZE, value);
            }
        }
        // The machine needs a moment for that. Only if it is still running after a
        // second, it has not understood.
        uint64_t until = arch_uptime_ns() + SECOND;
        while (arch_uptime_ns() < until) {
        }
    }
    kprintf("This machine cannot be switched off. The system is halted\n");
    arch_halt();
}
