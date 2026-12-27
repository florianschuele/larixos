// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// The ACPI table with fixed hardware details (FADT). The kernel needs the port of
// the ACPI timer from it, and what switches the machine off.

#ifndef LARIX_X86_64_FADT_H
#define LARIX_X86_64_FADT_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#include "acpi.h"

// Returns false if the machine has no such timer, or not at a port.
bool fadt_timer_port(const struct acpi_table *fadt, uint16_t *port);

// The ports to which the value that switches the machine off is written, and the
// physical address of the table with that value (DSDT). The second port is 0 if the
// machine has only one. Returns false if the table names no such port.
bool fadt_power(const struct acpi_table *fadt, uint16_t *first_port, uint16_t *second_port,
                uint64_t *dsdt);

// Looks in the content of the DSDT for the values that stand for "off" at the two
// ports. The table is a program in a language of its own (AML). This reads only the
// one object with the name _S5_, whose form is always the same.
bool fadt_off_values(const uint8_t *code, size_t length, uint8_t *first, uint8_t *second);

#endif
