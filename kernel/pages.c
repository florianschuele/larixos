// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// A bitmap with one bit for each page records which ones are in use.

#include "pages.h"

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#include "boot.h"
#include "panic.h"

enum { BITS = 64 }; // In one word of the bitmap.

static uint64_t physical_map;
static uint64_t *bitmap; // A bit is 1 if the page is in use or does not exist.
static size_t page_count; // Number of pages in the bitmap.
static size_t available;
static size_t first_free; // All pages before this one are in use.

struct range {
    size_t first;
    size_t end; // The first page behind it.
};

// Everything that the boot loader has described as memory, whoever uses it. The list
// of the boot loader itself is in memory that becomes free.
enum { MOST_REGIONS = 128 };
static struct {
    uint64_t start;
    uint64_t end;
} described[MOST_REGIONS];
static size_t described_count;

static bool in_use(size_t page)
{
    return (bitmap[page / BITS] >> page % BITS & 1) != 0;
}

static void mark_used(size_t first, size_t count)
{
    for (size_t page = first; page < first + count; page++) {
        bitmap[page / BITS] |= 1ULL << page % BITS;
    }
    available -= count;
}

static void mark_free(size_t first, size_t count)
{
    for (size_t page = first; page < first + count; page++) {
        bitmap[page / BITS] &= ~(1ULL << page % BITS);
    }
    available += count;
    if (first < first_free) {
        first_free = first;
    }
}

// The whole pages inside a region. Page 0 is never used, because its address
// means "no memory".
static struct range pages_of(const struct memory_region *region)
{
    struct range range = {
        .first = (region->start + PAGE_SIZE - 1) / PAGE_SIZE,
        .end = (region->start + region->size) / PAGE_SIZE,
    };
    if (range.first == 0) {
        range.first = 1;
    }
    if (range.end < range.first) {
        range.end = range.first;
    }
    return range;
}

// Memory that is free now or can become free later.
static bool is_usable(enum memory_type type)
{
    return type == MEMORY_FREE || type == MEMORY_BOOT_DATA || type == MEMORY_ACPI_TABLES;
}

// Finds free memory for the bitmap itself.
static size_t place_for_bitmap(const struct boot_info *info, size_t count)
{
    for (size_t i = 0; i < info->memory_count; i++) {
        struct range range = pages_of(&info->memory[i]);
        if (info->memory[i].type == MEMORY_FREE && range.end - range.first >= count) {
            return range.first;
        }
    }
    panic("not enough free memory");
}

static void add_regions(const struct boot_info *info, enum memory_type type)
{
    for (size_t i = 0; i < info->memory_count; i++) {
        if (info->memory[i].type == type) {
            struct range range = pages_of(&info->memory[i]);
            mark_free(range.first, range.end - range.first);
        }
    }
}

// Remembers a region. Whole pages count, because that is how memory is mapped.
static void describe(const struct memory_region *region)
{
    if (region->type == MEMORY_RESERVED || region->type == MEMORY_SCREEN) {
        return;
    }
    if (described_count == MOST_REGIONS) {
        panic("the boot loader describes too many regions of memory");
    }
    described[described_count].start = region->start / PAGE_SIZE * PAGE_SIZE;
    described[described_count].end =
        (region->start + region->size + PAGE_SIZE - 1) / PAGE_SIZE * PAGE_SIZE;
    described_count++;
}

bool pages_overlap_memory(uint64_t physical, uint64_t size)
{
    for (size_t i = 0; i < described_count; i++) {
        // The caller has made sure that the sum is not too large for a number.
        if (physical < described[i].end && physical + size > described[i].start) {
            return true;
        }
    }
    return false;
}

void pages_init(const struct boot_info *info)
{
    physical_map = info->physical_map;
    page_count = 0;
    described_count = 0;
    for (size_t i = 0; i < info->memory_count; i++) {
        describe(&info->memory[i]);
        struct range range = pages_of(&info->memory[i]);
        if (is_usable(info->memory[i].type) && range.end > page_count) {
            page_count = range.end;
        }
    }

    size_t words = (page_count + BITS - 1) / BITS;
    size_t bitmap_pages = (words * sizeof(*bitmap) + PAGE_SIZE - 1) / PAGE_SIZE;
    size_t bitmap_page = place_for_bitmap(info, bitmap_pages);
    bitmap = memory_at(bitmap_page * PAGE_SIZE);

    for (size_t i = 0; i < words; i++) {
        bitmap[i] = UINT64_MAX;
    }
    available = 0;
    first_free = page_count;
    add_regions(info, MEMORY_FREE);
    mark_used(bitmap_page, bitmap_pages);
}

void pages_add_boot_data(const struct boot_info *info)
{
    add_regions(info, MEMORY_BOOT_DATA);
}

uint64_t pages_allocate(size_t count)
{
    if (count == 0) {
        return 0;
    }

    size_t found = 0; // Connected free pages directly before the current one.
    size_t page = first_free;
    while (page < page_count) {
        if (page % BITS == 0 && bitmap[page / BITS] == UINT64_MAX) {
            found = 0;
            page += BITS;
            continue;
        }
        found = in_use(page) ? 0 : found + 1;
        page++;
        if (found == count) {
            size_t first = page - count;
            mark_used(first, count);
            // A single page is always the first free one, so everything up to it
            // is in use now.
            if (count == 1 || first == first_free) {
                first_free = page;
            }
            return first * PAGE_SIZE;
        }
    }
    return 0;
}

void pages_free(uint64_t physical, size_t count)
{
    size_t first = physical / PAGE_SIZE;
    if (physical % PAGE_SIZE != 0 || first == 0 || first >= page_count ||
        count > page_count - first) {
        panic("this memory cannot be freed");
    }
    for (size_t page = first; page < first + count; page++) {
        if (!in_use(page)) {
            panic("memory was freed twice");
        }
    }
    mark_free(first, count);
}

size_t pages_available(void)
{
    return available;
}

void *memory_at(uint64_t physical)
{
    return (void *)(physical_map + physical);
}

uint64_t memory_address(const void *memory)
{
    return (uintptr_t)memory - physical_map;
}
