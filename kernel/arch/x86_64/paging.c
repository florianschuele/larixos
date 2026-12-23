// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// Page tables translate virtual into physical addresses. They form a tree with
// four levels of 512 entries each. An entry holds the physical address of the
// next table and, at the last level, of the memory page itself. One level
// earlier, an entry can also map a large page of 2 MiB directly.

#include "paging.h"

#include <stddef.h>
#include <stdint.h>

#include "arch.h"
#include "boot.h"
#include "pages.h"
#include "panic.h"
#include "stack.h"

enum {
    ENTRIES = 512,
    TOP_LEVEL = 3,
    LARGE_LEVEL = 1,
    LARGE_PAGE_SIZE = ENTRIES * PAGE_SIZE,
};

// Bits of an entry. The address is in between.
#define PRESENT (1ULL << 0)
#define WRITABLE (1ULL << 1)
#define WRITE_THROUGH (1ULL << 3)
#define NOT_CACHED (1ULL << 4)
#define LARGE_PAGE (1ULL << 7)
#define NO_EXECUTE (1ULL << 63)
#define ADDRESS_MASK 0x000ffffffffff000ULL

// Collects several writes before sending them on, which makes the screen much
// faster. The boot loader has set up this combination of bits in the CPU. In a
// large page, bit 7 would have another meaning.
#define WRITE_COMBINING (1ULL << 7 | WRITE_THROUGH)

// Device registers get the last GiB of the address space, above the kernel.
#define DEVICE_AREA 0xffffffffc0000000ULL

// Set by the linker script. Each one is the start of a page.
extern const char kernel_code[];
extern const char kernel_constants[];
extern const char kernel_data[];
extern const char kernel_end[];

static uint64_t *top_table;
static uint64_t mapped_devices;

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

// Returns the entry for an address at a certain level, 0 being the last. Adds the
// tables that lead to it.
static uint64_t *entry_for(uint64_t address, int wanted_level)
{
    uint64_t *table = top_table;
    for (int level = TOP_LEVEL;; level--) {
        uint64_t *entry = &table[address >> (12 + 9 * level) & (ENTRIES - 1)];
        if (level == wanted_level) {
            return entry;
        }
        if ((*entry & PRESENT) == 0) {
            *entry = new_table() | PRESENT | WRITABLE;
        } else if ((*entry & LARGE_PAGE) != 0) {
            panic("two different mappings for the same address");
        }
        table = memory_at(*entry & ADDRESS_MASK);
    }
}

// Maps a range of addresses. All of them must be multiples of the page size.
static void map(uint64_t address, uint64_t physical, uint64_t size, uint64_t rights)
{
    while (size > 0) {
        if ((address | physical) % LARGE_PAGE_SIZE == 0 && size >= LARGE_PAGE_SIZE &&
            (rights & WRITE_COMBINING) == 0) {
            *entry_for(address, LARGE_LEVEL) = physical | rights | PRESENT | LARGE_PAGE;
            address += LARGE_PAGE_SIZE;
            physical += LARGE_PAGE_SIZE;
            size -= LARGE_PAGE_SIZE;
        } else {
            *entry_for(address, 0) = physical | rights | PRESENT;
            address += PAGE_SIZE;
            physical += PAGE_SIZE;
            size -= PAGE_SIZE;
        }
    }
}

// Nothing is both writable and executable, so that a bug cannot turn data into
// code.
static void map_kernel(uint64_t physical)
{
    uint64_t code = (uintptr_t)kernel_code;
    uint64_t constants = (uintptr_t)kernel_constants;
    uint64_t data = (uintptr_t)kernel_data;
    uint64_t guard = (uintptr_t)first_stack.guard;
    uint64_t stack = (uintptr_t)first_stack.stack;
    uint64_t end = (uintptr_t)kernel_end;

    map(code, physical, constants - code, 0);
    map(constants, physical + (constants - code), data - constants, NO_EXECUTE);
    map(data, physical + (data - code), guard - data, WRITABLE | NO_EXECUTE);
    map(stack, physical + (stack - code), end - stack, WRITABLE | NO_EXECUTE);
}

// Adds a region to the permanent mapping of all memory.
static void map_region(const struct boot_info *info, const struct memory_region *region)
{
    uint64_t rights = NO_EXECUTE;
    switch (region->type) {
    case MEMORY_FREE:
    case MEMORY_BOOT_DATA:
        rights |= WRITABLE;
        break;
    case MEMORY_SCREEN:
        rights |= WRITABLE | WRITE_COMBINING;
        break;
    case MEMORY_KERNEL:
    case MEMORY_ACPI_TABLES:
    case MEMORY_FIRMWARE:
        break; // Only for reading.
    case MEMORY_RESERVED:
        return;
    }

    uint64_t start = region->start / PAGE_SIZE * PAGE_SIZE;
    uint64_t end = (region->start + region->size + PAGE_SIZE - 1) / PAGE_SIZE * PAGE_SIZE;
    map(info->physical_map + start, start, end - start, rights);
}

void arch_paging_init(const struct boot_info *info)
{
    uint64_t physical = new_table();
    top_table = memory_at(physical);

    map_kernel(info->kernel);
    for (size_t i = 0; i < info->memory_count; i++) {
        map_region(info, &info->memory[i]);
    }

    __asm__ volatile("movq %0, %%cr3" : : "r"(physical) : "memory");
}

volatile uint32_t *map_device(uint64_t physical)
{
    uint64_t address = DEVICE_AREA + mapped_devices * PAGE_SIZE;
    mapped_devices++;
    // Registers change by themselves, so the CPU must not keep copies of them.
    map(address, physical, PAGE_SIZE, WRITABLE | WRITE_THROUGH | NOT_CACHED | NO_EXECUTE);
    return (volatile uint32_t *)address;
}

void map_memory(uint64_t address, uint64_t physical, uint64_t size)
{
    map(address, physical, size, WRITABLE | NO_EXECUTE);
}
