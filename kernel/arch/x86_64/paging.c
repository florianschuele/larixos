// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// Page tables translate virtual into physical addresses. They form a tree with
// four levels of 512 entries each. An entry holds the physical address of the
// next table and, at the last level, of the memory page itself.
//
// So far, this only adds device registers to the tables of the boot loader.

#include "paging.h"

#include <stddef.h>
#include <stdint.h>

#include "pages.h"
#include "panic.h"

enum {
    ENTRIES = 512,
};

// Bits of an entry. The address is in between.
#define PRESENT (1ULL << 0)
#define WRITABLE (1ULL << 1)
#define WRITE_THROUGH (1ULL << 3)
#define NOT_CACHED (1ULL << 4)
#define LARGE_PAGE (1ULL << 7)
#define NO_EXECUTE (1ULL << 63)
#define ADDRESS_MASK 0x000ffffffffff000ULL

// Device registers get the last GiB of the address space, above the kernel.
#define DEVICE_AREA 0xffffffffc0000000ULL

static uint64_t mapped_devices;

static uint64_t *top_table(void)
{
    uint64_t cr3;
    __asm__ volatile("movq %%cr3, %0" : "=r"(cr3));
    return memory_at(cr3 & ADDRESS_MASK);
}

// Returns the entry for an address at one level, 3 being the top and 0 the last.
static uint64_t *entry_for(uint64_t *table, uint64_t address, int level)
{
    return &table[address >> (12 + 9 * level) & (ENTRIES - 1)];
}

// Returns the physical address of an empty table.
static uint64_t new_table(void)
{
    uint64_t physical = pages_allocate(1);
    if (physical == 0) {
        panic("no memory left for a page table");
    }
    uint64_t *table = memory_at(physical);
    for (size_t i = 0; i < ENTRIES; i++) {
        table[i] = 0;
    }
    return physical;
}

volatile uint32_t *map_device(uint64_t physical)
{
    uint64_t address = DEVICE_AREA + mapped_devices * PAGE_SIZE;
    uint64_t *table = top_table();

    for (int level = 3; level > 0; level--) {
        uint64_t *entry = entry_for(table, address, level);
        if ((*entry & PRESENT) == 0) {
            *entry = new_table() | PRESENT | WRITABLE;
        } else if ((*entry & LARGE_PAGE) != 0) {
            panic("the address area for device registers is in use");
        }
        table = memory_at(*entry & ADDRESS_MASK);
    }

    uint64_t *entry = entry_for(table, address, 0);
    if ((*entry & PRESENT) != 0) {
        panic("the address area for device registers is in use");
    }
    // Registers change by themselves, so the CPU must not keep copies of them.
    *entry = physical | PRESENT | WRITABLE | WRITE_THROUGH | NOT_CACHED | NO_EXECUTE;
    mapped_devices++;

    return (volatile uint32_t *)address;
}
