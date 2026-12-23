// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// Each page of the heap is divided into slots of the same size. At its start is a
// header with a bitmap of the free slots. For each size, there is a list of the
// pages that still have some.

#include "heap.h"

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#include "pages.h"
#include "panic.h"

enum {
    BITS = 64, // In one word of the bitmap.
    WORDS = 4,
    HEADER_SIZE = 64,
    MARK = 0x68656170, // "heap", to recognise pages of the heap.
    FREED = 0xfd,      // Fills freed memory, so that using it is noticed sooner.
};

struct heap_page {
    uint32_t mark;
    uint16_t size; // Index in the list of sizes.
    uint16_t used; // Number of slots in use.
    struct heap_page *previous;
    struct heap_page *next;
    uint64_t free_slots[WORDS]; // A bit is 1 if the slot is free.
};
_Static_assert(sizeof(struct heap_page) <= HEADER_SIZE, "the header is too large");

// All are multiples of 16. The last two divide a page without its header into
// four and two slots.
static const size_t sizes[] = {16, 32, 64, 128, 256, 512, 1008, HEAP_LARGEST};
enum { SIZES = sizeof(sizes) / sizeof(sizes[0]) };
_Static_assert((PAGE_SIZE - HEADER_SIZE) / 16 <= WORDS * BITS, "the bitmap is too small");

// Pages with at least one free slot, for each size.
static struct heap_page *lists[SIZES];

static size_t slots_in_page(size_t size)
{
    return (PAGE_SIZE - HEADER_SIZE) / sizes[size];
}

static void add_to_list(struct heap_page *page)
{
    page->previous = NULL;
    page->next = lists[page->size];
    if (page->next != NULL) {
        page->next->previous = page;
    }
    lists[page->size] = page;
}

static void remove_from_list(struct heap_page *page)
{
    if (page->previous != NULL) {
        page->previous->next = page->next;
    } else {
        lists[page->size] = page->next;
    }
    if (page->next != NULL) {
        page->next->previous = page->previous;
    }
}

static void fill(uint8_t *memory, uint8_t value, size_t size)
{
    for (size_t i = 0; i < size; i++) {
        memory[i] = value;
    }
}

static struct heap_page *new_page(size_t size)
{
    uint64_t physical = pages_allocate(1);
    if (physical == 0) {
        return NULL;
    }
    struct heap_page *page = memory_at(physical);
    *page = (struct heap_page){.mark = MARK, .size = (uint16_t)size};
    for (size_t slot = 0; slot < slots_in_page(size); slot++) {
        page->free_slots[slot / BITS] |= 1ULL << slot % BITS;
    }
    add_to_list(page);
    return page;
}

// Marks a free slot as used and returns its number. There must be one.
static size_t take_slot(struct heap_page *page)
{
    size_t word = 0;
    while (page->free_slots[word] == 0) {
        word++;
    }
    size_t bit = (size_t)__builtin_ctzll(page->free_slots[word]);
    page->free_slots[word] &= ~(1ULL << bit);
    page->used++;
    return word * BITS + bit;
}

void *heap_allocate(size_t size)
{
    if (size > HEAP_LARGEST) {
        panic("the heap is only for small objects");
    }
    size_t index = 0;
    while (sizes[index] < size) {
        index++;
    }

    struct heap_page *page = lists[index];
    if (page == NULL) {
        page = new_page(index);
        if (page == NULL) {
            return NULL;
        }
    }
    size_t slot = take_slot(page);
    if (page->used == slots_in_page(index)) {
        remove_from_list(page);
    }

    uint8_t *memory = (uint8_t *)page + HEADER_SIZE + slot * sizes[index];
    fill(memory, 0, sizes[index]);
    return memory;
}

void heap_free(void *memory)
{
    if (memory == NULL) {
        return;
    }

    size_t offset = (uintptr_t)memory % PAGE_SIZE;
    struct heap_page *page = (struct heap_page *)((uintptr_t)memory - offset);
    if (offset < HEADER_SIZE || page->mark != MARK) {
        panic("this memory is not from the heap");
    }
    size_t size = sizes[page->size];
    size_t slot = (offset - HEADER_SIZE) / size;
    if ((offset - HEADER_SIZE) % size != 0 || slot >= slots_in_page(page->size)) {
        panic("this memory is not from the heap");
    }
    uint64_t bit = 1ULL << slot % BITS;
    if ((page->free_slots[slot / BITS] & bit) != 0) {
        panic("memory was freed twice");
    }

    bool was_full = page->used == slots_in_page(page->size);
    page->free_slots[slot / BITS] |= bit;
    page->used--;
    fill(memory, FREED, size);
    if (was_full) {
        add_to_list(page);
    }
    if (page->used == 0) {
        remove_from_list(page);
        page->mark = 0;
        pages_free(memory_address(page), 1);
    }
}
