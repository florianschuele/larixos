// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// The first program. It starts all others from the building blocks of the kernel
// and waits until they have ended. The ELF files are read by the same code that the
// kernel uses for this program, but here it runs without privileges.

#include <stdbool.h>

#include "elf.h"
#include "larix.h"
#include "pages.h"
#include "process.h"

enum { STACK_SIZE = 64 * 1024, MOST_PROGRAMS = 16 };

// Where this program maps the file and the memory it is filling at the moment.
#define FILE_ADDRESS 0x10000000ULL
#define WINDOW 0x20000000ULL

#define CHILD_STACK_END 0x7fffff000000ULL

// What elf_load() works with.
struct process {
    uint64_t handle;
    uint64_t window_shows; // Address in the new process.
};

// Creates memory in the new process that this program can access as well.
bool process_add_memory(struct process *process, uint64_t address, uint64_t size,
                        enum memory_rights rights)
{
    int64_t memory = create_memory(size);
    if (memory < 0) {
        return false;
    }
    bool ok = map(process->handle, (uint64_t)memory, address, rights) == 0 &&
              map(HANDLE_SELF, (uint64_t)memory, WINDOW, MEMORY_WRITE) == 0;
    // The mappings keep the memory alive.
    close((uint64_t)memory);
    process->window_shows = address;
    return ok;
}

bool process_fill(struct process *process, uint64_t address, const void *data, size_t size)
{
    volatile uint8_t *to = (volatile uint8_t *)(WINDOW + (address - process->window_shows));
    const uint8_t *from = data;
    for (size_t i = 0; i < size; i++) {
        to[i] = from[i];
    }
    return unmap(HANDLE_SELF, WINDOW) == 0;
}

static const char *load(struct process *process, uint64_t size)
{
    uint64_t start;
    const char *error = elf_load(process, (const void *)FILE_ADDRESS, size, &start);
    if (error != NULL) {
        return error;
    }
    if (!process_add_memory(process, CHILD_STACK_END - STACK_SIZE, STACK_SIZE,
                            MEMORY_WRITE) ||
        unmap(HANDLE_SELF, WINDOW) != 0) {
        return "there is no memory for its stack";
    }
    if (start_process(process->handle, start, CHILD_STACK_END, 0) != 0) {
        return "it cannot run at its start address";
    }
    return NULL;
}

static void report(const char *name, const char *text)
{
    print("starter: ");
    print(name);
    print(text);
    print("\n");
}

// Returns a handle for the running program, or an error.
static int64_t start_file(const char *name, uint64_t memory, uint64_t size)
{
    int64_t handle = create_process(name);
    if (handle < 0 || map(HANDLE_SELF, memory, FILE_ADDRESS, MEMORY_READ) != 0) {
        report(name, " cannot be created");
        return -1;
    }
    struct process process = {.handle = (uint64_t)handle};
    const char *error = load(&process, size);
    unmap(HANDLE_SELF, FILE_ADDRESS);
    if (error != NULL) {
        unmap(HANDLE_SELF, WINDOW); // In case it was in use at that moment.
        report(name, " cannot start, because");
        print("  ");
        print(error);
        print("\n");
        close((uint64_t)handle);
        return -1;
    }
    return handle;
}

int main(const void *argument)
{
    const struct file_list *list = argument;
    static int64_t running[MOST_PROGRAMS];

    for (uint64_t i = 0; i < list->count; i++) {
        running[i] = start_file(list->files[i].name, list->files[i].memory,
                                list->files[i].size);
    }
    for (uint64_t i = 0; i < list->count; i++) {
        if (running[i] < 0) {
            continue;
        }
        int64_t result = wait((uint64_t)running[i]);
        report(list->files[i].name, result == 0                 ? " ended"
                                    : result == PROCESS_CRASHED ? " crashed"
                                                                : " ended with an error");
        close((uint64_t)running[i]);
    }
    print("starter: all programs have ended\n");
    return 0;
}
