// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// Runs the heap on top of the page allocator, in normal memory.

#include <setjmp.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "boot.h"
#include "heap.h"
#include "pages.h"
#include "panic.h"

enum { PAGES = 300, FREE_PAGES = PAGES - 2 }; // Without page 0 and the bitmap.

static uint8_t *machine;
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
        printf("heap test: wrong: %s\n", what);
        failures++;
    }
}

static bool filled_with(const uint8_t *memory, uint8_t value, size_t size)
{
    for (size_t i = 0; i < size; i++) {
        if (memory[i] != value) {
            return false;
        }
    }
    return true;
}

static void test_sizes(void)
{
    static const struct {
        size_t size;
        size_t per_page;
    } cases[] = {
        {0, 252}, {1, 252}, {16, 252}, {17, 126}, {32, 126}, {64, 63}, {100, 31},
        {256, 15}, {500, 7}, {513, 4}, {1008, 4}, {1009, 2}, {HEAP_LARGEST, 2},
    };
    static uint8_t *objects[253];

    for (size_t c = 0; c < sizeof(cases) / sizeof(cases[0]); c++) {
        size_t count = cases[c].per_page;
        bool usable = true;
        for (size_t i = 0; i < count; i++) {
            objects[i] = heap_allocate(cases[c].size);
            usable &= objects[i] != NULL && (uintptr_t)objects[i] % 16 == 0 &&
                      filled_with(objects[i], 0, cases[c].size);
            memset(objects[i], (int)i, cases[c].size);
        }
        check(pages_available() == FREE_PAGES - 1, "objects fit into one page");
        objects[count] = heap_allocate(cases[c].size);
        check(pages_available() == FREE_PAGES - 2, "one more needs a second page");
        for (size_t i = 0; i < count; i++) {
            usable &= filled_with(objects[i], (uint8_t)i, cases[c].size);
        }
        check(usable, "empty, aligned and separate objects");
        for (size_t i = 0; i <= count; i++) {
            heap_free(objects[i]);
        }
        check(pages_available() == FREE_PAGES, "empty pages are given back");
    }
}

static void test_mistakes(void)
{
    uint8_t *a = heap_allocate(100);
    uint8_t *b = heap_allocate(100);
    heap_free(NULL);
    heap_free(a);
    check(filled_with(a, 0xfd, 100), "freed memory is overwritten");
    EXPECT_PANIC(heap_free(a), "memory was freed twice");
    EXPECT_PANIC(heap_free(b + 16), "this memory is not from the heap");
    EXPECT_PANIC(heap_free(b - 128 - 64), "this memory is not from the heap");
    // Behind the last slot of the page.
    EXPECT_PANIC(heap_free(b - 192 + 64 + 31 * 128), "this memory is not from the heap");
    uint64_t page = pages_allocate(1);
    memset(memory_at(page), 0, PAGE_SIZE);
    EXPECT_PANIC(heap_free((uint8_t *)memory_at(page) + 64),
                 "this memory is not from the heap");
    pages_free(page, 1);
    heap_free(b);
    EXPECT_PANIC(heap_free(b), "this memory is not from the heap");
    EXPECT_PANIC(heap_allocate(HEAP_LARGEST + 1), "the heap is only for small objects");
    check(pages_available() == FREE_PAGES, "mistakes change nothing");
}

static void test_no_memory(void)
{
    static void *objects[2 * PAGES];
    size_t count = 0;
    while ((objects[count] = heap_allocate(HEAP_LARGEST)) != NULL) {
        count++;
    }
    check(count == (size_t)2 * FREE_PAGES, "all memory is used");
    check(heap_allocate(1) == NULL, "no memory left");
    heap_free(objects[7]);
    check(heap_allocate(2000) == objects[7], "a freed slot is found again");
    for (size_t i = 0; i < count; i++) {
        heap_free(objects[i]);
    }
    check(pages_available() == FREE_PAGES, "all memory is free again");
}

static void test_random(void)
{
    enum { OBJECTS = 1000, STEPS = 500000 };
    static struct {
        uint8_t *memory;
        size_t size;
    } objects[OBJECTS];

    srand(1);
    bool intact = true;
    for (int step = 0; step < STEPS; step++) {
        int o = rand() % OBJECTS;
        if (objects[o].memory != NULL) {
            intact &= filled_with(objects[o].memory, (uint8_t)o, objects[o].size);
            heap_free(objects[o].memory);
            objects[o].memory = NULL;
        } else {
            // Small objects are more common.
            objects[o].size = (size_t)rand() % (HEAP_LARGEST >> rand() % 8) + 1;
            objects[o].memory = heap_allocate(objects[o].size);
            if (objects[o].memory != NULL) {
                memset(objects[o].memory, o, objects[o].size);
            }
        }
    }
    check(intact, "objects keep their content");
    for (int o = 0; o < OBJECTS; o++) {
        heap_free(objects[o].memory);
    }
    check(pages_available() == FREE_PAGES, "nothing is lost");
}

int main(void)
{
    machine = aligned_alloc(PAGE_SIZE, (size_t)PAGES * PAGE_SIZE);
    if (machine == NULL) {
        abort();
    }
    memset(machine, 0xaa, (size_t)PAGES * PAGE_SIZE);
    static struct memory_region region = {0, (uint64_t)PAGES * PAGE_SIZE, MEMORY_FREE};
    struct boot_info info = {.memory = &region, .memory_count = 1};
    info.physical_map = (uintptr_t)machine;
    pages_init(&info);

    test_sizes();
    test_mistakes();
    test_no_memory();
    test_random();
    free(machine);

    if (failures == 0) {
        printf("heap test: passed\n");
    }
    return failures == 0 ? 0 : 1;
}
