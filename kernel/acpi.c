// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

#include "acpi.h"

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#include "boot.h"

// The starting point (RSDP). It leads to a list of all tables. The first
// version has a list of 32-bit addresses (RSDT), later ones one of 64-bit
// addresses (XSDT).
struct __attribute__((packed)) root_pointer {
    char signature[8];
    uint8_t checksum;
    char oem_id[6];
    uint8_t revision;
    uint32_t rsdt;
    // From revision 2 on:
    uint32_t length;
    uint64_t xsdt;
    uint8_t extended_checksum;
    uint8_t reserved[3];
};
_Static_assert(sizeof(struct root_pointer) == 36, "wrong size of the RSDP");
_Static_assert(sizeof(struct acpi_table) == 36, "wrong size of a table header");

enum {
    FIRST_VERSION_SIZE = 20,
    LARGEST_TABLE = 16 * 1024 * 1024, // Anything longer must be damaged.
};

static bool same(const char *a, const char *b, size_t length)
{
    for (size_t i = 0; i < length; i++) {
        if (a[i] != b[i]) {
            return false;
        }
    }
    return true;
}

// All bytes of a valid structure add up to 0.
static bool checksum_ok(const void *start, size_t length)
{
    const uint8_t *bytes = start;
    uint8_t sum = 0;
    for (size_t i = 0; i < length; i++) {
        sum = (uint8_t)(sum + bytes[i]);
    }
    return sum == 0;
}

const struct acpi_table *acpi_table_at(const struct boot_info *info, uint64_t physical,
                                       const char *signature)
{
    if (physical == 0) {
        return NULL;
    }
    const struct acpi_table *table =
        (const struct acpi_table *)(info->physical_map + physical);
    if (!same(table->signature, signature, 4) || table->length < sizeof(*table) ||
        table->length > LARGEST_TABLE || !checksum_ok(table, table->length)) {
        return NULL;
    }
    return table;
}

const struct acpi_table *acpi_find(const struct boot_info *info, const char *signature)
{
    const struct root_pointer *root = info->acpi;
    if (root == NULL || !same(root->signature, "RSD PTR ", 8) ||
        !checksum_ok(root, FIRST_VERSION_SIZE)) {
        return NULL;
    }

    size_t entry_size = sizeof(uint64_t);
    const struct acpi_table *list = NULL;
    if (root->revision >= 2) {
        list = acpi_table_at(info, root->xsdt, "XSDT");
    }
    if (list == NULL) {
        entry_size = sizeof(uint32_t);
        list = acpi_table_at(info, root->rsdt, "RSDT");
    }
    if (list == NULL) {
        return NULL;
    }

    const uint8_t *entries = (const uint8_t *)(list + 1);
    size_t count = (list->length - sizeof(*list)) / entry_size;
    for (size_t i = 0; i < count; i++) {
        // The addresses are not aligned, so they are read byte by byte.
        uint64_t physical = 0;
        for (size_t b = entry_size; b > 0; b--) {
            physical = physical << 8 | entries[i * entry_size + b - 1];
        }
        const struct acpi_table *table = acpi_table_at(info, physical, signature);
        if (table != NULL) {
            return table;
        }
    }
    return NULL;
}
