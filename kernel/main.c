// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

#include <stddef.h>
#include <stdint.h>

#include "arch.h"
#include "boot.h"
#include "kprintf.h"
#include "screen.h"
#include "welcome.h"

static const char *const memory_type_names[] = {
    [MEMORY_FREE] = "free",
    [MEMORY_BOOT_DATA] = "boot data",
    [MEMORY_KERNEL] = "kernel",
    [MEMORY_SCREEN] = "screen",
    [MEMORY_ACPI_TABLES] = "ACPI tables",
    [MEMORY_RESERVED] = "reserved",
};

static void print_memory_map(const struct boot_info *info)
{
    uint64_t free = 0;

    kprintf("Memory map:\n");
    for (size_t i = 0; i < info->memory_count; i++) {
        const struct memory_region *region = &info->memory[i];
        kprintf("  %016lx - %016lx  %8lu KiB  %s\n", region->start,
                region->start + region->size - 1, region->size / 1024,
                memory_type_names[region->type]);
        if (region->type == MEMORY_FREE) {
            free += region->size;
        }
    }
    kprintf("%lu MiB free\n", free / (1024UL * 1024));
}

// Shows the uptime and sleeps in between.
_Noreturn static void run_clock(void)
{
    uint64_t shown = 0;
    welcome_show_uptime(shown);
    for (;;) {
        arch_wait_for_interrupt();
        uint64_t seconds = arch_uptime_ms() / 1000;
        if (seconds != shown) {
            if (shown == 0) {
                kprintf("The clock is running\n");
            }
            shown = seconds;
            welcome_show_uptime(shown);
        }
    }
}

_Noreturn void kernel_main(const struct boot_info *info)
{
    arch_serial_init();
    arch_exceptions_init();
    screen_init(&info->screen);
    welcome_show(&info->screen);
    if (info->screen.pixels != NULL) {
        kprintf("Screen: %zu x %zu pixels\n", info->screen.width, info->screen.height);
    } else {
        kprintf("No usable screen\n");
    }
    print_memory_map(info);
    arch_interrupts_init(info);

    // Last, so that it stays visible however long the messages above are.
    kprintf("Larix kernel started\n");
    run_clock();
}
