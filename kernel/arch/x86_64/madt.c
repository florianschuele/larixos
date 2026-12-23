// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

#include "madt.h"

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#include "acpi.h"

// After the header, the table has two more fields and then a list of entries
// with different types and lengths.
struct __attribute__((packed)) madt {
    struct acpi_table header;
    uint32_t local_apic;
    uint32_t flags;
};

struct __attribute__((packed)) entry {
    uint8_t type;
    uint8_t length;
};

struct __attribute__((packed)) io_apic_entry {
    struct entry entry;
    uint8_t id;
    uint8_t reserved;
    uint32_t address;
    uint32_t first_input;
};

struct __attribute__((packed)) override_entry {
    struct entry entry;
    uint8_t bus;
    uint8_t irq;
    uint32_t input;
    uint16_t flags;
};

struct __attribute__((packed)) local_apic_address_entry {
    struct entry entry;
    uint16_t reserved;
    uint64_t address;
};

enum {
    TYPE_IO_APIC = 1,
    TYPE_OVERRIDE = 2,
    TYPE_LOCAL_APIC_ADDRESS = 5,
};

// Values of the two fields in the flags of an override.
enum {
    POLARITY_MASK = 0x3,
    ACTIVE_LOW = 0x3,
    TRIGGER_MASK = 0xc,
    LEVEL = 0xc,
};

static void read_entry(const struct entry *entry, struct interrupt_controllers *result)
{
    if (entry->type == TYPE_IO_APIC && entry->length >= sizeof(struct io_apic_entry)) {
        const struct io_apic_entry *e = (const struct io_apic_entry *)entry;
        // Large machines have several. The classic interrupts are at the first.
        if (e->first_input == 0) {
            result->io_apic = e->address;
        }
    } else if (entry->type == TYPE_OVERRIDE &&
               entry->length >= sizeof(struct override_entry)) {
        const struct override_entry *e = (const struct override_entry *)entry;
        if (e->irq < ISA_IRQS) {
            result->isa[e->irq].input = e->input;
            result->isa[e->irq].active_low = (e->flags & POLARITY_MASK) == ACTIVE_LOW;
            result->isa[e->irq].level = (e->flags & TRIGGER_MASK) == LEVEL;
        }
    } else if (entry->type == TYPE_LOCAL_APIC_ADDRESS &&
               entry->length >= sizeof(struct local_apic_address_entry)) {
        result->local_apic = ((const struct local_apic_address_entry *)entry)->address;
    }
}

bool madt_read(const struct acpi_table *madt, struct interrupt_controllers *result)
{
    if (madt->length < sizeof(struct madt)) {
        return false;
    }

    *result = (struct interrupt_controllers){
        .local_apic = ((const struct madt *)madt)->local_apic,
    };
    // Without an override, interrupt N uses input N.
    for (uint32_t i = 0; i < ISA_IRQS; i++) {
        result->isa[i].input = i;
    }

    const uint8_t *next = (const uint8_t *)madt + sizeof(struct madt);
    const uint8_t *end = (const uint8_t *)madt + madt->length;
    while ((size_t)(end - next) >= sizeof(struct entry)) {
        const struct entry *entry = (const struct entry *)next;
        if (entry->length < sizeof(*entry) || entry->length > end - next) {
            break; // Damaged. Keep what was read so far.
        }
        read_entry(entry, result);
        next += entry->length;
    }
    return result->io_apic != 0;
}
