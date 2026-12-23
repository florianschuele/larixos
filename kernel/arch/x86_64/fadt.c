// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

#include "fadt.h"

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#include "acpi.h"

struct __attribute__((packed)) fadt {
    struct acpi_table header;
    uint8_t unused_1[40];
    uint32_t timer_port;
    uint8_t unused_2[11];
    uint8_t timer_length; // In bytes, 0 if there is no timer.
    uint8_t unused_3[116];
    // Newer tables repeat the address in a form that also allows other places
    // than ports.
    uint8_t timer_space;
    uint8_t timer_details[3];
    uint64_t timer_address;
};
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
    if (fadt->length < offsetof(struct fadt, unused_3) ||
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
