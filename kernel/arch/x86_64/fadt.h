// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// The ACPI table with fixed hardware details (FADT). The kernel needs only the
// port of the ACPI timer from it.

#ifndef LARIX_X86_64_FADT_H
#define LARIX_X86_64_FADT_H

#include <stdbool.h>
#include <stdint.h>

#include "acpi.h"

// Returns false if the machine has no such timer, or not at a port.
bool fadt_timer_port(const struct acpi_table *fadt, uint16_t *port);

#endif
