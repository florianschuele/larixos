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

// Where this program maps the file and the memory it is filling at the moment, and
// the list of all files.
#define FILE_ADDRESS 0x10000000ULL
#define WINDOW 0x20000000ULL
#define LIST_ADDRESS 0x30000000ULL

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

// Which programs can use which channel, and how. The handles get the numbers 1, 2 and
// so on, in this order.
static const struct {
    const char *name;
    int channel;
    uint64_t rights;
    uint64_t label;
} plan[] = {
    {"echo", 0, RIGHT_RECEIVE, 0},   {"victim", 1, RIGHT_RECEIVE, 0},
    {"ping", 0, RIGHT_CALL, 77},     {"ping", 1, RIGHT_CALL, 1},
    {"crowd1", 0, RIGHT_CALL, 1},    {"crowd2", 0, RIGHT_CALL, 2},
    {"crowd3", 0, RIGHT_CALL, 3},    {"speed", 0, RIGHT_CALL, 0},
    {"blocked", 0, RIGHT_CALL, 0},
    {"calculator", 2, RIGHT_RECEIVE, 0},
    {"asker", 2, RIGHT_CALL | RIGHT_NOTIFY | RIGHT_GIVE, 0},
};
enum { CHANNELS = 3 };
static uint64_t channels[CHANNELS];

static bool same(const char *a, const char *b)
{
    while (*a != '\0' && *a == *b) {
        a++;
        b++;
    }
    return *a == *b;
}

static bool give_channels(uint64_t process, const char *name)
{
    // One program plays a driver, and can use every device.
    if (same(name, "devices") &&
        (give(process, HANDLE_ALL_PORTS, RIGHT_READ | RIGHT_WRITE | RIGHT_GIVE, 0) < 0 ||
         give(process, HANDLE_ALL_INTERRUPTS, RIGHT_CONTROL | RIGHT_GIVE, 0) < 0 ||
         give(process, HANDLE_DEVICE_MEMORY, RIGHT_GIVE, 0) < 0)) {
        return false;
    }
    for (size_t i = 0; i < sizeof(plan) / sizeof(plan[0]); i++) {
        if (same(plan[i].name, name) &&
            give(process, channels[plan[i].channel], plan[i].rights, plan[i].label) < 0) {
            return false;
        }
    }
    return true;
}

static void report(const char *name, const char *text)
{
    PRINT("starter: ", name, text, "\n");
}

// Returns a handle for the running program, or an error.
static int64_t start_file(const char *name, uint64_t memory, uint64_t size)
{
    int64_t handle = create_process(name);
    if (handle < 0 || !give_channels((uint64_t)handle, name) ||
        map(HANDLE_SELF, memory, FILE_ADDRESS, MEMORY_READ) != 0) {
        report(name, " cannot be created");
        return -1;
    }
    struct process process = {.handle = (uint64_t)handle};
    const char *error = load(&process, size);
    unmap(HANDLE_SELF, FILE_ADDRESS);
    if (error != NULL) {
        unmap(HANDLE_SELF, WINDOW); // In case it was in use at that moment.
        PRINT("starter: ", name, " cannot start, because ", error, "\n");
        close((uint64_t)handle);
        return -1;
    }
    return handle;
}

int main(const void *argument)
{
    (void)argument;
    if (map(HANDLE_SELF, HANDLE_FILE_LIST, LIST_ADDRESS, MEMORY_READ) != 0) {
        PRINT("starter: there is no list of files\n");
        return 1;
    }
    const struct file_list *list = (const struct file_list *)LIST_ADDRESS;
    static int64_t running[MOST_PROGRAMS];

    for (size_t i = 0; i < CHANNELS; i++) {
        channels[i] = (uint64_t)create_channel();
    }
    for (uint64_t i = 0; i < list->count; i++) {
        running[i] = start_file(list->files[i].name, list->files[i].memory,
                                list->files[i].size);
    }
    // Only the services themselves can receive now, so a crash is noticed.
    uint64_t echo = (uint64_t)give(HANDLE_SELF, channels[0], RIGHT_CALL, 0);
    for (size_t i = 0; i < CHANNELS; i++) {
        close(channels[i]);
    }

    for (uint64_t i = 0; i < list->count; i++) {
        if (running[i] < 0) {
            continue;
        }
        // The service comes last in the list. It ends only when it is asked to.
        if (same(list->files[i].name, "echo")) {
            static struct message end = {.size = 1, .data = {ECHO_END}};
            call(echo, &end, TIME_FOREVER);
        }
        int64_t result = wait((uint64_t)running[i]);
        report(list->files[i].name, result == 0                 ? " ended"
                                    : result == PROCESS_CRASHED ? " crashed"
                                                                : " ended with an error");
        close((uint64_t)running[i]);
    }
    PRINT("starter: all programs have ended\n");
    return 0;
}
