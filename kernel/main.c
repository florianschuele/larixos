// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

#include <stddef.h>
#include <stdint.h>

#include "arch.h"
#include "boot.h"
#include "kprintf.h"
#include "object.h"
#include "pages.h"
#include "panic.h"
#include "process.h"
#include "program.h"
#include "screen.h"
#include "syscall.h"
#include "thread.h"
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

// Shows everything that is typed. Backspace never goes back further than the
// start of the line.
static _Noreturn void run_keyboard(void *argument)
{
    (void)argument;
    size_t length = 0;
    for (;;) {
        char c = arch_read_key();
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
}

static _Noreturn void run_clock(void *argument)
{
    (void)argument;
    for (;;) {
        uint64_t now = arch_uptime_ns();
        welcome_show_uptime(now / SECOND);
        thread_sleep(SECOND - now % SECOND);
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
    threads_init();
    arch_interrupts_init(info);
    thread_sleep(MILLISECOND); // Returns only if the timer works.
    kprintf("The clock is running\n");

    // Last, so that it stays visible however long the messages above are.
    kprintf("Larix kernel started\n");

    if (!thread_create("clock", PRIORITY_NORMAL, run_clock, NULL) ||
        !thread_create("keyboard", PRIORITY_NORMAL, run_keyboard, NULL)) {
        panic("not enough memory for the first threads");
    }
    struct process *first = program_start_first(info);
    if (first != NULL) {
        object_release((struct object *)first);
    }
    thread_exit();
}
