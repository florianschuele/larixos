// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// Runs the page allocator on a small imitation of a machine, and compares it with
// a simple list of what must be in use.

#include <setjmp.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "boot.h"
#include "pages.h"
#include "panic.h"

enum { PAGES = 1000 };

static uint8_t *memory;
static int failures;
static jmp_buf after_panic;
static const char *panic_reason;

// Takes the place of the real one.
_Noreturn void panic(const char *reason)
{
    panic_reason = reason;
    longjmp(after_panic, 1);
}

#define EXPECT_PANIC(action, reason) \
    do { \
        panic_reason = "none"; \
        if (setjmp(after_panic) == 0) { \
            action; \
        } \
        check(strcmp(panic_reason, reason) == 0, #action); \
    } while (0)

static void check(bool ok, const char *what)
{
    if (!ok) {
        printf("pages test: wrong: %s\n", what);
        failures++;
    }
}

// Free are the pages 0 to 9, 21 to 99 and 200 to 899. The edges of the second
// region are in the middle of a page.
static const struct memory_region regions[] = {
    {0, 10 * PAGE_SIZE, MEMORY_FREE},
    {10 * PAGE_SIZE, 10 * PAGE_SIZE, MEMORY_RESERVED},
    {20 * PAGE_SIZE + 1, 80 * PAGE_SIZE + 7, MEMORY_FREE},
    {150 * PAGE_SIZE, 10, MEMORY_FREE},
    {160 * PAGE_SIZE, 40 * PAGE_SIZE, MEMORY_KERNEL},
    {200 * PAGE_SIZE, 700 * PAGE_SIZE, MEMORY_FREE},
    {900 * PAGE_SIZE, 100 * PAGE_SIZE, MEMORY_BOOT_DATA},
    {0xfd00000000, 0x300000000, MEMORY_RESERVED},
};
enum { FREE_AT_START = 9 + 79 + 700 - 1 }; // Without page 0 and the bitmap.

static void start(void)
{
    static const struct boot_info empty;
    struct boot_info info = empty;
    info.memory = regions;
    info.memory_count = sizeof(regions) / sizeof(regions[0]);
    info.physical_map = (uintptr_t)memory;
    memset(memory, 0xaa, (size_t)PAGES * PAGE_SIZE);
    pages_init(&info);
}

static bool may_be_used(size_t page)
{
    return (page >= 1 && page < 10) || (page >= 21 && page < 100) ||
           (page >= 200 && page < 900);
}

static void test_all_pages(void)
{
    start();
    check(pages_available() == FREE_AT_START, "number of free pages");

    static bool seen[PAGES];
    size_t count = 0;
    bool valid = true;
    for (uint64_t page = pages_allocate(1); page != 0; page = pages_allocate(1)) {
        size_t number = page / PAGE_SIZE;
        valid &= page % PAGE_SIZE == 0 && may_be_used(number) && !seen[number];
        seen[number] = true;
        memset(memory_at(page), 0x55, PAGE_SIZE); // Must not damage the bitmap.
        count++;
    }
    check(valid, "every page is free memory and appears once");
    check(count == FREE_AT_START && pages_available() == 0, "all pages are found");

    pages_free(300 * PAGE_SIZE, 1);
    check(pages_allocate(2) == 0, "one page is not enough for two");
    check(pages_allocate(1) == 300 * PAGE_SIZE, "a freed page is found again");
}

static void test_boot_data(void)
{
    start();
    struct boot_info info = {.memory = regions, .memory_count = 7};
    pages_add_boot_data(&info);
    check(pages_available() == FREE_AT_START + 100, "memory of the boot loader");
    check(pages_allocate(800) == 200 * PAGE_SIZE, "connected with its neighbour");
}

static void test_connected(void)
{
    start();
    check(pages_allocate(0) == 0, "no pages");
    check(pages_allocate(701) == 0, "larger than every region");
    check(pages_allocate(700) == 200 * PAGE_SIZE, "a whole region");
    check(pages_allocate(79) == 21 * PAGE_SIZE, "region with incomplete pages");
    check(pages_allocate(1) != 0, "small gaps are not forgotten");
    pages_free(250 * PAGE_SIZE, 64);
    check(pages_allocate(65) == 0, "gap too small");
    check(pages_allocate(64) == 250 * PAGE_SIZE, "gap of the right size");
}

static void test_mistakes(void)
{
    start();
    uint64_t block = pages_allocate(20);
    pages_free(block + 5 * PAGE_SIZE, 1);
    EXPECT_PANIC(pages_free(block, 20), "memory was freed twice");
    EXPECT_PANIC(pages_free(block + 5 * PAGE_SIZE, 1), "memory was freed twice");
    EXPECT_PANIC(pages_free(block + 1, 1), "this memory cannot be freed");
    EXPECT_PANIC(pages_free(0, 1), "this memory cannot be freed");
    EXPECT_PANIC(pages_free(0xfd00000000, 1), "this memory cannot be freed");
    EXPECT_PANIC(pages_free(999 * PAGE_SIZE, 2), "this memory cannot be freed");
    EXPECT_PANIC(pages_free(block, SIZE_MAX), "this memory cannot be freed");
    check(pages_available() == FREE_AT_START - 19, "mistakes change nothing");

    static const struct memory_region none[] = {{0, 4096, MEMORY_FREE}};
    static struct boot_info info = {.memory = none, .memory_count = 1};
    EXPECT_PANIC(pages_init(&info), "not enough free memory");
}

// Every block is filled with its own number. A wrong number later on means that
// two blocks shared a page.
// Reserved regions and the gaps between regions can contain devices. Everything
// else is memory, whoever uses it.
static void test_devices(void)
{
    start();
    check(pages_overlap_memory(0, PAGE_SIZE), "free memory is memory");
    check(pages_overlap_memory(5 * PAGE_SIZE, 1), "a single byte of memory");
    check(pages_overlap_memory(170 * PAGE_SIZE, PAGE_SIZE), "the kernel is memory");
    check(pages_overlap_memory(950 * PAGE_SIZE, PAGE_SIZE), "boot data is memory");
    check(!pages_overlap_memory(10 * PAGE_SIZE, 10 * PAGE_SIZE), "a reserved region");
    check(!pages_overlap_memory(0xfd00000000, PAGE_SIZE), "a far reserved region");
    check(!pages_overlap_memory(100 * PAGE_SIZE + PAGE_SIZE, 49 * PAGE_SIZE), "a gap");
    check(!pages_overlap_memory(1000 * PAGE_SIZE, 1ULL << 40), "behind all memory");
    check(pages_overlap_memory(9 * PAGE_SIZE, 2 * PAGE_SIZE), "the end of memory");
    check(pages_overlap_memory(19 * PAGE_SIZE, 2 * PAGE_SIZE), "the start of memory");
    check(pages_overlap_memory(10 * PAGE_SIZE, 200 * PAGE_SIZE), "memory in the middle");
    // Memory is mapped in whole pages, so a page with a little memory in it counts.
    check(pages_overlap_memory(150 * PAGE_SIZE + 100, 1), "the rest of a page");
    check(pages_overlap_memory(20 * PAGE_SIZE, 1), "the start of a page");
}

static void test_random(void)
{
    enum { BLOCKS = 100, STEPS = 200000 };
    static struct {
        uint64_t start;
        size_t count;
    } blocks[BLOCKS];

    start();
    srand(1);
    size_t used = 0;
    bool intact = true;
    bool counted = true;
    for (int step = 0; step < STEPS; step++) {
        int b = rand() % BLOCKS;
        if (blocks[b].start != 0) {
            for (size_t i = 0; i < blocks[b].count; i++) {
                int *page = memory_at(blocks[b].start + i * PAGE_SIZE);
                intact &= *page == b;
            }
            pages_free(blocks[b].start, blocks[b].count);
            used -= blocks[b].count;
            blocks[b].start = 0;
        } else {
            size_t count = rand() % 4 == 0 ? (size_t)rand() % 60 + 1 : 1;
            blocks[b].start = pages_allocate(count);
            blocks[b].count = count;
            if (blocks[b].start != 0) {
                used += count;
            }
            for (size_t i = 0; blocks[b].start != 0 && i < count; i++) {
                int *page = memory_at(blocks[b].start + i * PAGE_SIZE);
                *page = b;
            }
        }
        counted &= pages_available() == FREE_AT_START - used;
    }
    check(intact, "blocks never share a page");
    check(counted, "number of free pages after each step");

    for (int b = 0; b < BLOCKS; b++) {
        if (blocks[b].start != 0) {
            pages_free(blocks[b].start, blocks[b].count);
        }
    }
    check(pages_available() == FREE_AT_START, "everything is free at the end");
    check(pages_allocate(700) == 200 * PAGE_SIZE, "and connected again");
}

int main(void)
{
    memory = aligned_alloc(PAGE_SIZE, (size_t)PAGES * PAGE_SIZE);
    if (memory == NULL) {
        abort();
    }
    test_all_pages();
    test_boot_data();
    test_connected();
    test_mistakes();
    test_devices();
    test_random();
    free(memory);

    if (failures == 0) {
        printf("pages test: passed\n");
    }
    return failures == 0 ? 0 : 1;
}
