// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// ACPI tables describe the hardware. The firmware leaves them in memory. The
// kernel reads only the few it needs itself, everything else belongs in
// drivers.

#ifndef LARIX_ACPI_H
#define LARIX_ACPI_H

#include <stdint.h>

#include "boot.h"

// Every table starts with this header. The length includes the header.
struct __attribute__((packed)) acpi_table {
    char signature[4];
    uint32_t length;
    uint8_t revision;
    uint8_t checksum;
    char oem_id[6];
    char oem_table_id[8];
    uint32_t oem_revision;
    uint32_t creator_id;
    uint32_t creator_revision;
};

// Finds a table by the four letters of its signature. Returns NULL if it does
// not exist or is damaged.
const struct acpi_table *acpi_find(const struct boot_info *info, const char *signature);

#endif
