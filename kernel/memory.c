// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

#include "memory.h"

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#include "heap.h"
#include "lock.h"
#include "object.h"
#include "pages.h"

// How many pages are cleared without a pause.
enum { PAGES_AT_ONCE = 64 };

static struct memory *create(uint64_t physical, size_t pages, bool allocated)
{
    struct memory *memory = heap_allocate(sizeof(*memory));
    if (memory != NULL) {
        *memory = (struct memory){
            .object = {.type = OBJECT_MEMORY, .references = 1},
            .physical = physical,
            .pages = pages,
            .allocated = allocated,
        };
    }
    return memory;
}

struct memory *memory_create(size_t pages)
{
    uint64_t physical = pages_allocate(pages);
    if (physical == 0) {
        return NULL;
    }
    // Otherwise, a program could read what another one has left behind. Clearing
    // much memory takes long, so more urgent threads get a chance in between. Nobody
    // else knows these pages yet.
    uint64_t *words = memory_at(physical);
    for (size_t page = 0; page < pages; page++) {
        if (page != 0 && page % PAGES_AT_ONCE == 0) {
            kernel_pause();
        }
        for (size_t i = 0; i < PAGE_SIZE / sizeof(*words); i++) {
            words[page * (PAGE_SIZE / sizeof(*words)) + i] = 0;
        }
    }
    struct memory *memory = create(physical, pages, true);
    if (memory == NULL) {
        pages_free(physical, pages);
    }
    return memory;
}

struct memory *memory_from(uint64_t physical, size_t pages)
{
    return create(physical, pages, false);
}

struct memory *memory_from_device(uint64_t physical, size_t pages)
{
    struct memory *memory = create(physical, pages, false);
    if (memory != NULL) {
        memory->device = true;
    }
    return memory;
}

void memory_destroy(struct memory *memory)
{
    if (memory->allocated) {
        pages_free(memory->physical, memory->pages);
    }
    heap_free(memory);
}
