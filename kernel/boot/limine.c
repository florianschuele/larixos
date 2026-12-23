// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// Hand-over from the Limine boot loader. This is the only file in the kernel
// that knows its protocol. It translates Limine's data into struct boot_info.

#include <limine.h>
#include <stddef.h>
#include <stdint.h>

#include "arch.h"
#include "boot.h"
#include "kprintf.h"

// Limine searches the loaded kernel for the magic numbers in these objects and
// writes its answers into them before the kernel starts. The compiler does not
// know that, hence "volatile" and "used".

// The protocol revision that the kernel expects. Limine sets the last number
// to 0 if it supports it.
__attribute__((used, aligned(8)))
static volatile uint64_t base_revision[3] = LIMINE_BASE_REVISION(6);

__attribute__((used, aligned(8)))
static volatile struct limine_memmap_request memory_map_request = {
    .id = LIMINE_MEMMAP_REQUEST_ID,
};

enum { MAX_REGIONS = 256 };

static struct memory_region regions[MAX_REGIONS];
static struct boot_info boot_info = {.memory = regions};

_Noreturn void boot_start(void);

static _Noreturn void fail(const char *reason)
{
    arch_serial_init();
    kprintf("Larix cannot start: %s\n", reason);
    arch_halt();
}

static enum memory_type translate_type(uint64_t type)
{
    switch (type) {
    case LIMINE_MEMMAP_USABLE:
        return MEMORY_FREE;
    case LIMINE_MEMMAP_BOOTLOADER_RECLAIMABLE:
        return MEMORY_BOOT_DATA;
    case LIMINE_MEMMAP_EXECUTABLE_AND_MODULES:
        return MEMORY_KERNEL;
    case LIMINE_MEMMAP_FRAMEBUFFER:
        return MEMORY_SCREEN;
    case LIMINE_MEMMAP_ACPI_RECLAIMABLE:
        return MEMORY_ACPI_TABLES;
    default:
        // Reserved or broken memory, and all types added in the future.
        return MEMORY_RESERVED;
    }
}

static void translate_memory_map(void)
{
    const struct limine_memmap_response *map = memory_map_request.response;
    if (map == NULL) {
        fail("the boot loader provides no memory map");
    }
    if (map->entry_count > MAX_REGIONS) {
        fail("the memory map has too many entries");
    }

    for (size_t i = 0; i < map->entry_count; i++) {
        const struct limine_memmap_entry *entry = map->entries[i];
        regions[i] = (struct memory_region){
            .start = entry->base,
            .size = entry->length,
            .type = translate_type(entry->type),
        };
    }
    boot_info.memory_count = map->entry_count;
}

// Entry point of the kernel, named in the linker script. Limine jumps here with
// a valid stack and interrupts disabled. There is no caller to return to.
_Noreturn void boot_start(void)
{
    if (!LIMINE_BASE_REVISION_SUPPORTED(base_revision)) {
        fail("the boot loader is too old");
    }
    translate_memory_map();
    kernel_main(&boot_info);
}
