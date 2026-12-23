// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

#include <stddef.h>
#include <stdint.h>

#include "arch.h"
#include "boot.h"
#include "kprintf.h"
#include "lock.h"
#include "pages.h"
#include "screen.h"
#include "welcome.h"

static const char *const memory_type_names[] = {
    [MEMORY_FREE] = "free",
    [MEMORY_BOOT_DATA] = "boot data",
    [MEMORY_KERNEL] = "kernel",
    [MEMORY_SCREEN] = "screen",
    [MEMORY_ACPI_TABLES] = "ACPI tables",
    [MEMORY_FIRMWARE] = "firmware",
    [MEMORY_RESERVED] = "reserved",
};

static void print_memory_map(const struct boot_info *info)
{
    kprintf("Memory map:\n");
    for (size_t i = 0; i < info->memory_count; i++) {
        const struct memory_region *region = &info->memory[i];
        kprintf("  %016lx - %016lx  %8lu KiB  %s\n", region->start,
                region->start + region->size - 1, region->size / 1024,
                memory_type_names[region->type]);
    }
}

// Shows a typed character. Backspace never goes back further than the start of
// the typed line.
static void echo(char c)
{
    static size_t length;

    if (c == '\n') {
        kprintf("\n");
        length = 0;
    } else if (c == '\b') {
        if (length > 0) {
            kprintf("\b \b");
            length--;
        }
    } else if (c >= ' ') {
        kprintf("%c", c);
        length++;
    }
}

// Shows the uptime and everything that is typed, and sleeps in between.
_Noreturn static void run(void)
{
    uint64_t shown = arch_uptime_ms() / 1000;
    welcome_show_uptime(shown);
    for (;;) {
        kernel_wait_for_interrupt();

        for (char c = arch_read_key(); c != 0; c = arch_read_key()) {
            echo(c);
        }

        uint64_t seconds = arch_uptime_ms() / 1000;
        if (seconds != shown) {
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
    pages_init(info);
    arch_paging_init(info);
    pages_add_boot_data(info);
    kprintf("%zu MiB free\n", pages_available() * PAGE_SIZE / (1024UL * 1024));
    arch_interrupts_init(info);
    while (arch_uptime_ms() == 0) {
        kernel_wait_for_interrupt();
    }
    kprintf("The clock is running\n");

    // Last, so that it stays visible however long the messages above are.
    kprintf("Larix kernel started\n");
    run();
}
