// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// A kernel that allocates and frees memory at random for a while. The build
// links it in place of kernel/main.c and sets SECONDS.

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#include "arch.h"
#include "boot.h"
#include "heap.h"
#include "kprintf.h"
#include "lock.h"
#include "pages.h"
#include "panic.h"
#include "syscall.h"

enum {
    BLOCKS = 4000,
    LARGEST_PAGES = 16,
    STEPS_PER_ROUND = 10000,
    WORD = sizeof(uint64_t),
};

static struct {
    uint64_t *memory; // NULL if there is none at the moment.
    uint64_t physical; // Only for whole pages, otherwise 0.
    size_t words;
    uint64_t content; // In every word.
} blocks[BLOCKS];

// A simple generator of random numbers (xorshift). It always returns the same
// sequence, so that an error can be repeated.
static uint64_t random_number(void)
{
    static uint64_t state = 0x9e3779b97f4a7c15;
    state ^= state << 13;
    state ^= state >> 7;
    state ^= state << 17;
    return state;
}

static void allocate(size_t b)
{
    size_t pages = 0;
    if (random_number() % 8 == 0) {
        pages = random_number() % LARGEST_PAGES + 1;
        blocks[b].physical = pages_allocate(pages);
        blocks[b].memory = blocks[b].physical != 0 ? memory_at(blocks[b].physical) : NULL;
        blocks[b].words = pages * PAGE_SIZE / WORD;
    } else {
        // Small objects are more common.
        size_t size = random_number() % (HEAP_LARGEST >> random_number() % 6) + 1;
        blocks[b].physical = 0;
        blocks[b].memory = heap_allocate(size);
        blocks[b].words = size / WORD;
    }
    if (blocks[b].memory == NULL) {
        panic("no memory left, although the test needs only a part of it");
    }
    blocks[b].content = random_number();
    for (size_t i = 0; i < blocks[b].words; i++) {
        blocks[b].memory[i] = blocks[b].content;
    }
}

static void release(size_t b)
{
    for (size_t i = 0; i < blocks[b].words; i++) {
        if (blocks[b].memory[i] != blocks[b].content) {
            panic("the content of a block has changed");
        }
    }
    if (blocks[b].physical != 0) {
        pages_free(blocks[b].physical, blocks[b].words * WORD / PAGE_SIZE);
    } else {
        heap_free(blocks[b].memory);
    }
    blocks[b].memory = NULL;
}

_Noreturn void kernel_main(const struct boot_info *info)
{
    arch_serial_init();
    arch_exceptions_init();
    pages_init(info);
    arch_paging_init(info);
    pages_add_boot_data(info);
    arch_interrupts_init(info);

    size_t before = pages_available();
    uint64_t rounds = 0;
    uint64_t minutes = 0;
    while (arch_uptime_ns() < SECONDS * SECOND) {
        for (int step = 0; step < STEPS_PER_ROUND; step++) {
            size_t b = random_number() % BLOCKS;
            if (blocks[b].memory == NULL) {
                allocate(b);
            } else {
                release(b);
            }
        }
        rounds++;
        // The time advances only here.
        kernel_wait_for_interrupt();
        if (arch_uptime_ns() / (60 * SECOND) != minutes) {
            minutes = arch_uptime_ns() / (60 * SECOND);
            kprintf("%lu minutes, %lu million steps\n", minutes,
                    rounds * STEPS_PER_ROUND / 1000000);
        }
    }

    for (size_t b = 0; b < BLOCKS; b++) {
        if (blocks[b].memory != NULL) {
            release(b);
        }
    }
    kprintf("%lu thousand steps in %d seconds\n", rounds * STEPS_PER_ROUND / 1000, SECONDS);
    kprintf("%zu pages lost\n", before - pages_available());
    kprintf("The system is halted\n");
    arch_halt();
}
