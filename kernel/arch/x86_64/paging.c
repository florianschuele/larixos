// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// Page tables translate virtual into physical addresses. They form a tree with
// four levels of 512 entries each. An entry holds the physical address of the
// next table and, at the last level, of the memory page itself. One level
// earlier, an entry can also map a large page of 2 MiB directly.

#include "paging.h"

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#include "arch.h"
#include "boot.h"
#include "pages.h"
#include "panic.h"
#include "syscall.h"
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
#define USER (1ULL << 2) // Programs have access as well.
#define WRITE_THROUGH (1ULL << 3)
#define NOT_CACHED (1ULL << 4)
#define DEVICE (1ULL << 9) // The CPU ignores this bit. It marks registers of devices.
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

static uint64_t kernel_space; // Physical address of the top table.
static uint64_t mapped_devices;

// Returns the physical address of an empty table, or 0 if there is no memory.
static uint64_t new_table(void)
{
    uint64_t physical = pages_allocate(1);
    if (physical == 0) {
        return 0;
    }
    uint64_t *table = memory_at(physical);
    for (size_t i = 0; i < ENTRIES; i++) {
        table[i] = 0;
    }
    return physical;
}

// Returns the entry for an address at a certain level, 0 being the last. Adds the
// tables that lead to it, with these rights. Returns NULL if there is no memory.
static uint64_t *entry_for(uint64_t space, uint64_t address, int wanted_level,
                           uint64_t table_rights)
{
    uint64_t *table = memory_at(space);
    for (int level = TOP_LEVEL;; level--) {
        uint64_t *entry = &table[address >> (12 + 9 * level) & (ENTRIES - 1)];
        if (level == wanted_level) {
            return entry;
        }
        if ((*entry & PRESENT) == 0) {
            uint64_t new = new_table();
            if (new == 0) {
                return NULL;
            }
            *entry = new | table_rights;
        } else if ((*entry & LARGE_PAGE) != 0) {
            panic("two different mappings for the same address");
        }
        table = memory_at(*entry & ADDRESS_MASK);
    }
}

static uint64_t *kernel_entry_for(uint64_t address, int level)
{
    uint64_t *entry = entry_for(kernel_space, address, level, PRESENT | WRITABLE);
    if (entry == NULL) {
        panic("no memory left for a page table");
    }
    return entry;
}

// Maps a range of addresses for the kernel. All of them must be multiples of the
// page size.
static void map(uint64_t address, uint64_t physical, uint64_t size, uint64_t rights)
{
    while (size > 0) {
        if ((address | physical) % LARGE_PAGE_SIZE == 0 && size >= LARGE_PAGE_SIZE &&
            (rights & WRITE_COMBINING) == 0) {
            *kernel_entry_for(address, LARGE_LEVEL) = physical | rights | PRESENT | LARGE_PAGE;
            address += LARGE_PAGE_SIZE;
            physical += LARGE_PAGE_SIZE;
            size -= LARGE_PAGE_SIZE;
        } else {
            *kernel_entry_for(address, 0) = physical | rights | PRESENT;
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

static uint64_t used_space[ARCH_MOST_CPUS]; // By each CPU core.

static void use_space(uint64_t space)
{
    used_space[arch_cpu()] = space;
    __asm__ volatile("movq %0, %%cr3" : : "r"(space) : "memory");
}

uint64_t paging_kernel_space(void)
{
    return kernel_space;
}

void paging_forget(void)
{
    // Loading the same tables again makes the CPU forget everything about them.
    __asm__ volatile("movq %%cr3, %%rax; movq %%rax, %%cr3" : : : "rax", "memory");
}

// If the CPU can do it, let it report when the kernel runs code of a program or
// uses its memory directly. Both would be mistakes.
static void protect_from_programs(void)
{
    enum { FEATURES = 7, NO_USER_CODE = 1 << 7, NO_USER_DATA = 1 << 20 };
    enum { CR4_NO_USER_CODE = 1 << 20, CR4_NO_USER_DATA = 1 << 21 };

    uint32_t highest = 0;
    uint32_t features = 0;
    uint32_t ecx = 0;
    uint32_t edx;
    __asm__ volatile("cpuid" : "=a"(highest), "=b"(features), "+c"(ecx), "=d"(edx) : "a"(0));
    if (highest < FEATURES) {
        return;
    }
    uint32_t eax = FEATURES;
    ecx = 0;
    __asm__ volatile("cpuid" : "+a"(eax), "=b"(features), "+c"(ecx), "=d"(edx));

    uint64_t cr4;
    __asm__ volatile("movq %%cr4, %0" : "=r"(cr4));
    if ((features & NO_USER_CODE) != 0) {
        cr4 |= CR4_NO_USER_CODE;
    }
    if ((features & NO_USER_DATA) != 0) {
        cr4 |= CR4_NO_USER_DATA;
    }
    __asm__ volatile("movq %0, %%cr4" : : "r"(cr4));
}

void paging_init_cpu(void)
{
    use_space(kernel_space);
    protect_from_programs();
}

void arch_paging_init(const struct boot_info *info)
{
    kernel_space = new_table();
    if (kernel_space == 0) {
        panic("no memory left for a page table");
    }

    map_kernel(info->kernel);
    for (size_t i = 0; i < info->memory_count; i++) {
        map_region(info, &info->memory[i]);
    }

    use_space(kernel_space);
    protect_from_programs();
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

uint64_t arch_space_create(void)
{
    uint64_t space = new_table();
    if (space == 0) {
        return 0;
    }
    // The upper half is the same everywhere, so that interrupts and system calls
    // find the kernel. Programs cannot use it, because USER is missing there.
    uint64_t *table = memory_at(space);
    const uint64_t *kernel_table = memory_at(kernel_space);
    for (size_t i = ENTRIES / 2; i < ENTRIES; i++) {
        table[i] = kernel_table[i];
    }
    return space;
}

bool arch_space_map(uint64_t space, uint64_t address, uint64_t physical,
                    enum memory_rights rights, bool device)
{
    uint64_t *entry = entry_for(space, address, 0, PRESENT | WRITABLE | USER);
    if (entry == NULL || (*entry & PRESENT) != 0) {
        return false;
    }
    uint64_t bits = PRESENT | USER;
    if (rights == MEMORY_WRITE) {
        bits |= WRITABLE;
    }
    if (rights != MEMORY_EXECUTE) {
        bits |= NO_EXECUTE;
    }
    if (device) {
        bits |= DEVICE | WRITE_THROUGH | NOT_CACHED;
    }
    *entry = physical | bits;
    return true;
}

// Returns the last entry for an address of a program, or NULL if nothing is mapped.
static uint64_t *existing_entry(uint64_t space, uint64_t address)
{
    if (address >= ARCH_USER_END) {
        return NULL;
    }
    uint64_t *table = memory_at(space);
    for (int level = TOP_LEVEL;; level--) {
        uint64_t *entry = &table[address >> (12 + 9 * level) & (ENTRIES - 1)];
        if ((*entry & PRESENT) == 0) {
            return NULL;
        }
        if (level == 0) {
            return entry;
        }
        table = memory_at(*entry & ADDRESS_MASK);
    }
}

void arch_space_unmap(uint64_t space, uint64_t address)
{
    uint64_t *entry = existing_entry(space, address);
    if (entry != NULL) {
        *entry = 0;
        // The CPU remembers translations. Switching to another address space makes it
        // forget them, but this one can be in use at the moment.
        __asm__ volatile("invlpg (%0)" : : "r"(address) : "memory");
    }
}

uint64_t arch_space_find(uint64_t space, uint64_t address, enum access access)
{
    const uint64_t *entry = existing_entry(space, address);
    if (entry == NULL || (*entry & DEVICE) != 0 ||
        (access == ACCESS_WRITE && (*entry & WRITABLE) == 0)) {
        return 0;
    }
    return (*entry & ADDRESS_MASK) + address % PAGE_SIZE;
}

// Frees a table and the ones that its first entries lead to. The calls are at most
// four levels deep.
// NOLINTNEXTLINE(misc-no-recursion)
static void free_table(uint64_t physical, int level, size_t entries)
{
    const uint64_t *table = memory_at(physical);
    for (size_t i = 0; i < entries; i++) {
        if (level > 0 && (table[i] & PRESENT) != 0) {
            free_table(table[i] & ADDRESS_MASK, level - 1, ENTRIES);
        }
    }
    pages_free(physical, 1);
}

void arch_space_destroy(uint64_t space)
{
    for (size_t cpu = 0; cpu < ARCH_MOST_CPUS; cpu++) {
        if (space == used_space[cpu]) {
            panic("this address space is still in use");
        }
    }
    free_table(space, TOP_LEVEL, ENTRIES / 2);
}

void arch_space_use(uint64_t space)
{
    if (space == 0) {
        space = kernel_space;
    }
    if (space != used_space[arch_cpu()]) {
        use_space(space);
    }
}
