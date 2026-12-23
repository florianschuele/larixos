// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

#include "process.h"

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#include "arch.h"
#include "heap.h"
#include "pages.h"
#include "thread.h"

struct process {
    const char *name;
    uint64_t space;
    size_t threads;
    uint64_t start_address;
    uint64_t start_stack;
};

struct process *process_create(const char *name)
{
    struct process *process = heap_allocate(sizeof(*process));
    if (process == NULL) {
        return NULL;
    }
    process->name = name;
    process->space = arch_space_create();
    if (process->space == 0) {
        heap_free(process);
        return NULL;
    }
    return process;
}

void process_discard(struct process *process)
{
    arch_space_destroy(process->space);
    heap_free(process);
}

static uint64_t empty_page(void)
{
    uint64_t physical = pages_allocate(1);
    if (physical != 0) {
        uint64_t *words = memory_at(physical);
        for (size_t i = 0; i < PAGE_SIZE / sizeof(*words); i++) {
            words[i] = 0;
        }
    }
    return physical;
}

bool process_add_memory(struct process *process, uint64_t address, uint64_t size,
                        enum memory_rights rights)
{
    if (address % PAGE_SIZE != 0 || size % PAGE_SIZE != 0 || address < ARCH_USER_START ||
        address > ARCH_USER_END || size > ARCH_USER_END - address ||
        size / PAGE_SIZE > pages_available()) {
        return false;
    }
    for (uint64_t end = address + size; address < end; address += PAGE_SIZE) {
        uint64_t physical = empty_page();
        if (physical == 0) {
            return false;
        }
        if (!arch_space_map(process->space, address, physical, rights)) {
            pages_free(physical, 1);
            return false;
        }
    }
    return true;
}

static void copy(uint8_t *to, const uint8_t *from, size_t size)
{
    for (size_t i = 0; i < size; i++) {
        to[i] = from[i];
    }
}

// How much of the data is in the same page as its start.
static size_t part_in_page(uint64_t address, size_t size)
{
    size_t left = PAGE_SIZE - address % PAGE_SIZE;
    return size < left ? size : left;
}

// The kernel never uses an address from a program directly. It looks up where the
// memory is and goes through the permanent mapping. So a wrong address can only
// lead to an error here.
bool process_fill(struct process *process, uint64_t address, const void *data,
                  size_t size)
{
    const uint8_t *from = data;
    while (size > 0) {
        uint64_t physical = arch_space_find(process->space, address);
        if (physical == 0) {
            return false;
        }
        size_t part = part_in_page(address, size);
        copy(memory_at(physical), from, part);
        address += part;
        from += part;
        size -= part;
    }
    return true;
}

bool process_read(struct process *process, uint64_t address, void *data, size_t size)
{
    uint8_t *to = data;
    while (size > 0) {
        uint64_t physical = arch_space_find(process->space, address);
        if (physical == 0) {
            return false;
        }
        size_t part = part_in_page(address, size);
        copy(to, memory_at(physical), part);
        address += part;
        to += part;
        size -= part;
    }
    return true;
}

static void enter(void *argument)
{
    const struct process *process = argument;
    arch_user_enter(process->start_address, process->start_stack);
}

bool process_start(struct process *process, uint64_t address, uint64_t stack)
{
    // Jumping to an address that cannot exist would crash the kernel, not the program.
    if (arch_space_find(process->space, address) == 0) {
        return false;
    }
    process->start_address = address;
    process->start_stack = stack;
    if (!thread_create_in(process, process->name, PRIORITY_NORMAL, enter, process)) {
        return false;
    }
    process->threads++;
    return true;
}

void process_thread_ended(struct process *process)
{
    process->threads--;
    if (process->threads == 0) {
        process_discard(process);
    }
}

struct process *process_current(void)
{
    return thread_process();
}

uint64_t process_space(const struct process *process)
{
    return process != NULL ? process->space : 0;
}
