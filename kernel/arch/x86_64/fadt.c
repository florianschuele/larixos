// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

#include "fadt.h"

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#include "acpi.h"

struct __attribute__((packed)) fadt {
    struct acpi_table header;
    uint8_t unused_1[4];
    uint32_t dsdt;
    uint8_t unused_2[20];
    uint32_t power_port[2]; // The second one is 0 if there is only one.
    uint8_t unused_3[4];
    uint32_t timer_port;
    uint8_t unused_4[11];
    uint8_t timer_length; // In bytes, 0 if there is no timer.
    uint8_t unused_5[48];
    uint64_t long_dsdt; // Newer tables repeat the address with 64 bits.
    uint8_t unused_6[60];
    // Newer tables repeat the address in a form that also allows other places
    // than ports.
    uint8_t timer_space;
    uint8_t timer_details[3];
    uint64_t timer_address;
};
_Static_assert(offsetof(struct fadt, dsdt) == 40, "wrong place of the DSDT");
_Static_assert(offsetof(struct fadt, power_port) == 64, "wrong place of the power ports");
_Static_assert(offsetof(struct fadt, long_dsdt) == 140, "wrong place of the long address");
_Static_assert(offsetof(struct fadt, timer_port) == 76, "wrong place of the port");
_Static_assert(offsetof(struct fadt, timer_length) == 91, "wrong place of the length");
_Static_assert(offsetof(struct fadt, timer_space) == 208, "wrong place of the address");

enum {
    TIMER_LENGTH = 4,
    SPACE_PORT = 1,
};

bool fadt_timer_port(const struct acpi_table *fadt, uint16_t *port)
{
    const struct fadt *f = (const struct fadt *)fadt;
    if (fadt->length < offsetof(struct fadt, unused_5) ||
        f->timer_length != TIMER_LENGTH) {
        return false;
    }

    uint64_t address = f->timer_port;
    if (fadt->length >= sizeof(struct fadt) && f->timer_address != 0) {
        if (f->timer_space != SPACE_PORT) {
            return false;
        }
        address = f->timer_address;
    }
    if (address == 0 || address > UINT16_MAX) {
        return false;
    }
    *port = (uint16_t)address;
    return true;
}

bool fadt_power(const struct acpi_table *fadt, uint16_t *first_port, uint16_t *second_port,
                uint64_t *dsdt)
{
    const struct fadt *f = (const struct fadt *)fadt;
    if (fadt->length < offsetof(struct fadt, unused_5) || f->power_port[0] == 0 ||
        f->power_port[0] > UINT16_MAX || f->power_port[1] > UINT16_MAX) {
        return false;
    }
    *first_port = (uint16_t)f->power_port[0];
    *second_port = (uint16_t)f->power_port[1];
    *dsdt = f->dsdt;
    if (fadt->length >= offsetof(struct fadt, unused_6) && f->long_dsdt != 0) {
        *dsdt = f->long_dsdt;
    }
    return *dsdt != 0;
}

// The bytes of AML that this code knows.
enum {
    AML_ZERO = 0x00,
    AML_ONE = 0x01,
    AML_NAME = 0x08,
    AML_BYTE = 0x0a,
    AML_PACKAGE = 0x12,
};

// Reads a small number of a package. Returns how many bytes it takes, or 0.
static size_t small_number(const uint8_t *code, size_t length, uint8_t *value)
{
    if (length >= 1 && (code[0] == AML_ZERO || code[0] == AML_ONE)) {
        *value = code[0];
        return 1;
    }
    if (length >= 2 && code[0] == AML_BYTE) {
        *value = code[1];
        return 2;
    }
    return 0;
}

bool fadt_off_values(const uint8_t *code, size_t length, uint8_t *first, uint8_t *second)
{
    static const uint8_t NAME[] = {AML_NAME, '_', 'S', '5', '_', AML_PACKAGE};
    for (size_t at = 0; at + sizeof NAME < length; at++) {
        size_t same = 0;
        while (same < sizeof NAME && code[at + same] == NAME[same]) {
            same++;
        }
        if (same != sizeof NAME) {
            continue;
        }
        // The length of the package takes one byte and as many more as its two
        // highest bits say. The number of elements follows.
        size_t rest = at + sizeof NAME;
        rest += 1 + (size_t)(code[rest] >> 6) + 1;
        if (rest >= length) {
            return false;
        }
        size_t used = small_number(code + rest, length - rest, first);
        if (used == 0) {
            return false;
        }
        rest += used;
        return small_number(code + rest, length - rest, second) != 0;
    }
    return false;
}
