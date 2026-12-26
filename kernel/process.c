// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

#include "process.h"

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#include "arch.h"
#include "channel.h"
#include "heap.h"
#include "memory.h"
#include "object.h"
#include "pages.h"
#include "syscall.h"
#include "thread.h"

struct mapping {
    struct mapping *next;
    struct memory *memory;
    uint64_t address;
};

struct process {
    struct object object;
    enum { NEW, RUNNING, ENDED } state;
    char name[LONGEST_NAME + 1];
    unsigned priority; // Of its thread. No process can give another one a higher one.
    uint64_t space;
    struct mapping *mappings;
    struct thread *thread; // While it is running.
    int64_t result; // After its end.
    struct wait_queue waiting_for_end;
    struct channel *watcher; // Gets a notification at the end. NULL if nobody asked.
    uint64_t watcher_bits;
    uint64_t start_address;
    uint64_t start_stack;
    uint64_t start_argument;
    struct handle_table handles;
};
_Static_assert(sizeof(struct process) <= HEAP_LARGEST, "a process is too large");

struct process *process_create(const char *name, size_t length)
{
    struct process *process = heap_allocate(sizeof(*process));
    if (process == NULL) {
        return NULL;
    }
    process->object = (struct object){.type = OBJECT_PROCESS, .references = 1};
    process->state = NEW;
    // A process is as urgent as the one that has created it, unless that one says
    // otherwise. The kernel itself creates the first process, and processes in tests.
    struct process *creator = process_current();
    process->priority = creator != NULL ? creator->priority : PRIORITY_NORMAL;
    for (size_t i = 0; i < length && i < LONGEST_NAME; i++) {
        process->name[i] = name[i];
    }
    process->space = arch_space_create();
    if (process->space == 0) {
        heap_free(process);
        return NULL;
    }
    return process;
}

static void unmap_pages(struct process *process, uint64_t address, size_t count)
{
    for (size_t i = 0; i < count; i++) {
        arch_space_unmap(process->space, address + i * PAGE_SIZE);
    }
}

int64_t process_map(struct process *process, struct memory *memory, uint64_t address,
                    enum memory_rights rights)
{
    if (process->state == ENDED) {
        return ERROR_WRONG_STATE;
    }
    if (address % PAGE_SIZE != 0 || address < ARCH_USER_START || address > ARCH_USER_END ||
        memory->pages > (ARCH_USER_END - address) / PAGE_SIZE) {
        return ERROR_BAD_ADDRESS;
    }
    for (size_t i = 0; i < memory->pages; i++) {
        if (arch_space_find(process->space, address + i * PAGE_SIZE, ACCESS_ANY) != 0) {
            return ERROR_BAD_ADDRESS;
        }
    }

    struct mapping *mapping = heap_allocate(sizeof(*mapping));
    if (mapping == NULL) {
        return ERROR_NO_MEMORY;
    }
    for (size_t i = 0; i < memory->pages; i++) {
        if (!arch_space_map(process->space, address + i * PAGE_SIZE,
                            memory->physical + i * PAGE_SIZE, rights, memory->device)) {
            unmap_pages(process, address, i);
            heap_free(mapping);
            return ERROR_NO_MEMORY;
        }
    }
    object_keep(&memory->object);
    *mapping = (struct mapping){
        .next = process->mappings, .memory = memory, .address = address,
    };
    process->mappings = mapping;
    return 0;
}

// NOLINTNEXTLINE(misc-no-recursion): see object_release().
int64_t process_unmap(struct process *process, uint64_t address)
{
    struct mapping **place = &process->mappings;
    while (*place != NULL && (*place)->address != address) {
        place = &(*place)->next;
    }
    struct mapping *mapping = *place;
    if (mapping == NULL) {
        return ERROR_BAD_ADDRESS;
    }
    *place = mapping->next;
    unmap_pages(process, address, mapping->memory->pages);
    object_release(&mapping->memory->object);
    heap_free(mapping);
    return 0;
}

bool process_add_memory(struct process *process, uint64_t address, uint64_t size,
                        enum memory_rights rights)
{
    if (size == 0 || size % PAGE_SIZE != 0 || size > LARGEST_MEMORY) {
        return false;
    }
    struct memory *memory = memory_create(size / PAGE_SIZE);
    if (memory == NULL) {
        return false;
    }
    int64_t result = process_map(process, memory, address, rights);
    object_release(&memory->object);
    return result == 0;
}

// Eight bytes at any address, not only at a multiple of eight, and of any type.
struct __attribute__((packed, may_alias)) word {
    uint64_t value;
};

// Copies eight bytes at a time as long as possible. Every message goes through here.
static void copy(uint8_t *to, const uint8_t *from, size_t size)
{
    for (; size >= sizeof(struct word); size -= sizeof(struct word)) {
        *(struct word *)to = *(const struct word *)from;
        to += sizeof(struct word);
        from += sizeof(struct word);
    }
    for (; size > 0; size--) {
        *to++ = *from++;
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
static bool copy_to(struct process *process, uint64_t address, const void *data,
                    size_t size, enum access access)
{
    const uint8_t *from = data;
    while (size > 0) {
        uint64_t physical = arch_space_find(process->space, address, access);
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

bool process_fill(struct process *process, uint64_t address, const void *data,
                  size_t size)
{
    return copy_to(process, address, data, size, ACCESS_ANY);
}

bool process_write(struct process *process, uint64_t address, const void *data,
                   size_t size)
{
    return copy_to(process, address, data, size, ACCESS_WRITE);
}

bool process_can_write(struct process *process, uint64_t address, size_t size)
{
    while (size > 0) {
        if (arch_space_find(process->space, address, ACCESS_WRITE) == 0) {
            return false;
        }
        size_t part = part_in_page(address, size);
        address += part;
        size -= part;
    }
    return true;
}

bool process_read(struct process *process, uint64_t address, void *data, size_t size)
{
    uint8_t *to = data;
    while (size > 0) {
        uint64_t physical = arch_space_find(process->space, address, ACCESS_ANY);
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

int64_t process_give(struct process *process, const struct handle *handle)
{
    if (process->state == ENDED) {
        return ERROR_WRONG_STATE;
    }
    // Otherwise, two processes could keep each other alive without ever running.
    if (process->state == NEW && handle->object->type == OBJECT_PROCESS &&
        ((struct process *)handle->object)->state == NEW) {
        return ERROR_WRONG_STATE;
    }
    return handle_add(&process->handles, handle);
}

static void enter(void *argument)
{
    const struct process *process = argument;
    process_before_running();
    arch_user_enter(process->start_address, process->start_stack, process->start_argument);
}

_Static_assert(PRIORITY_LOWEST >= 1 && PRIORITY_HIGHEST == PRIORITIES - 1,
               "the priorities of processes are not those of threads");

int64_t process_set_priority(struct process *process, uint64_t priority)
{
    if (process->state != NEW) {
        return ERROR_WRONG_STATE;
    }
    if (priority < PRIORITY_LOWEST || priority > PRIORITY_HIGHEST) {
        return ERROR_BAD_ARGUMENT;
    }
    // The kernel itself can choose any priority.
    struct process *current = process_current();
    if (current != NULL && priority > current->priority) {
        return ERROR_NO_RIGHT;
    }
    process->priority = (unsigned)priority;
    return 0;
}

int64_t process_start(struct process *process, uint64_t address, uint64_t stack,
                      uint64_t argument)
{
    if (process->state != NEW) {
        return ERROR_WRONG_STATE;
    }
    // Jumping to an address that cannot exist would crash the kernel, not the program.
    if (arch_space_find(process->space, address, ACCESS_ANY) == 0) {
        return ERROR_BAD_ADDRESS;
    }
    process->start_address = address;
    process->start_stack = stack;
    process->start_argument = argument;
    process->thread =
        thread_create_in(process, process->name, process->priority, enter, process);
    if (process->thread == NULL) {
        return ERROR_NO_MEMORY;
    }
    process->state = RUNNING;
    // If something else ends the program, for example an exception, this remains.
    process->result = PROCESS_CRASHED;
    object_keep(&process->object); // For the thread.
    return 0;
}

int64_t process_wait(struct process *process)
{
    if (process->state == NEW || process == process_current()) {
        return ERROR_WRONG_STATE;
    }
    object_keep(&process->object);
    // Waiting stops early if the waiting process itself has to end.
    while (process->state != ENDED &&
           thread_wait_until(&process->waiting_for_end, TIME_FOREVER)) {
    }
    // In that case, nobody sees the result.
    int64_t result = process->state == ENDED ? process->result : ERROR_WRONG_STATE;
    object_release(&process->object);
    return result;
}

_Noreturn void process_exit(int64_t result)
{
    process_current()->result = result;
    thread_exit();
}

int64_t process_end(struct process *process)
{
    if (process->state == NEW) {
        return ERROR_WRONG_STATE;
    }
    if (process->state == RUNNING) {
        thread_end(process->thread);
    }
    return 0;
}

// Forgets who asked for a notification, with or without sending it.
static void drop_watcher(struct process *process, bool notify)
{
    struct channel *channel = process->watcher;
    if (channel == NULL) {
        return;
    }
    process->watcher = NULL;
    if (notify) {
        // If nobody can receive any more, nobody wants to know.
        channel_notify(channel, process->watcher_bits);
    }
    object_release((struct object *)channel);
}

int64_t process_watch(struct process *process, struct channel *channel, uint64_t bits)
{
    if (bits == 0) {
        return ERROR_BAD_ARGUMENT;
    }
    if (process->state == ENDED) {
        return channel_notify(channel, bits);
    }
    drop_watcher(process, false);
    object_keep((struct object *)channel);
    process->watcher = channel;
    process->watcher_bits = bits;
    return 0;
}

void process_before_running(void)
{
    // One of these threads may be the one that ends this process. After this line,
    // nothing else runs until the program does.
    thread_check_priority();
    if (thread_ending()) {
        process_exit(PROCESS_ENDED);
    }
}

// Gives back everything that the process has used, except for the structure itself.
// NOLINTNEXTLINE(misc-no-recursion): see object_release().
static void clean_up(struct process *process)
{
    process->state = ENDED;
    while (process->mappings != NULL) {
        process_unmap(process, process->mappings->address);
    }
    handle_remove_all(&process->handles);
    arch_space_destroy(process->space);
    process->space = 0;
}

void process_thread_ended(struct process *process)
{
    process->thread = NULL;
    clean_up(process);
    thread_wake(&process->waiting_for_end);
    drop_watcher(process, true);
    object_release(&process->object);
}

// NOLINTNEXTLINE(misc-no-recursion): see object_release().
void process_destroy(struct process *process)
{
    if (process->state == NEW) {
        clean_up(process);
        drop_watcher(process, false);
    }
    heap_free(process);
}

struct process *process_current(void)
{
    return thread_process();
}

struct handle_table *process_handles(struct process *process)
{
    return &process->handles;
}

uint64_t process_space(const struct process *process)
{
    return process != NULL ? process->space : 0;
}
