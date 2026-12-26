// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

#include "program.h"

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#include "arch.h"
#include "boot.h"
#include "device.h"
#include "elf.h"
#include "kprintf.h"
#include "memory.h"
#include "object.h"
#include "pages.h"
#include "process.h"
#include "syscall.h"

enum { STACK_SIZE = 64 * 1024 };

#define STACK_ADDRESS (ARCH_USER_END - STACK_SIZE)

static size_t text_length(const char *text)
{
    size_t length = 0;
    while (text[length] != '\0') {
        length++;
    }
    return length;
}

// Gives an object to the first program. Returns the number of the handle or an error.
static int64_t give_new(struct process *process, struct object *object, uint32_t rights)
{
    if (object == NULL) {
        return ERROR_NO_MEMORY;
    }
    const struct handle handle = {.object = object, .rights = rights};
    int64_t number = process_give(process, &handle);
    object_release(object);
    return number;
}

// Everything that programs can ever do with devices starts from these three handles.
static bool give_devices(struct process *process)
{
    return give_new(process, (struct object *)ports_create(0, ARCH_PORTS),
                    RIGHT_READ | RIGHT_WRITE | RIGHT_GIVE) == HANDLE_ALL_PORTS &&
           give_new(process, (struct object *)interrupts_create(0, ARCH_INTERRUPT_LINES),
                    RIGHT_CONTROL | RIGHT_GIVE) == HANDLE_ALL_INTERRUPTS &&
           give_new(process, (struct object *)device_memory_create(), RIGHT_GIVE) ==
               HANDLE_DEVICE_MEMORY;
}

// Adds a handle for a list of all files except the first one, and then one for each
// of them. The table is still empty, so the list gets the number HANDLE_FILE_LIST.
static const char *give_files(struct process *process, const struct boot_info *info)
{
    struct memory *memory = memory_create((sizeof(struct file_list) + PAGE_SIZE - 1) /
                                          PAGE_SIZE);
    if (memory == NULL) {
        return "there is not enough memory";
    }
    struct file_list *list = memory_at(memory->physical);
    const struct handle list_handle = {.object = &memory->object, .rights = RIGHT_READ};
    int64_t error = process_give(process, &list_handle);
    if (error >= 0 && !give_devices(process)) {
        error = ERROR_NO_MEMORY;
    }

    for (size_t i = 1; i < info->file_count && error >= 0 && list->count < MOST_FILES; i++) {
        const struct boot_file *file = &info->files[i];
        struct memory *content = memory_from(memory_address(file->data),
                                             (file->size + PAGE_SIZE - 1) / PAGE_SIZE);
        if (content == NULL) {
            error = ERROR_NO_MEMORY;
            break;
        }
        const struct handle handle = {
            .object = &content->object, .rights = RIGHT_READ | RIGHT_GIVE,
        };
        error = process_give(process, &handle);
        object_release(&content->object);

        for (size_t c = 0; c < LONGEST_NAME && file->name[c] != '\0'; c++) {
            list->files[list->count].name[c] = file->name[c];
        }
        list->files[list->count].size = file->size;
        list->files[list->count].memory = (uint64_t)error;
        list->count++;
    }
    object_release(&memory->object);
    return error < 0 ? "it cannot get the other files" : NULL;
}

static const char *load_and_start(struct process *process, const struct boot_info *info)
{
    uint64_t start;
    const char *error = elf_load(process, info->files[0].data, info->files[0].size, &start);
    if (error == NULL) {
        error = give_files(process, info);
    }
    if (error != NULL) {
        return error;
    }
    if (!process_add_memory(process, STACK_ADDRESS, STACK_SIZE, MEMORY_WRITE)) {
        return "there is no memory for its stack";
    }
    if (process_start(process, start, ARCH_USER_END, 0) != 0) {
        return "it cannot run at its start address, or there is not enough memory";
    }
    return NULL;
}

struct process *program_start_first(const struct boot_info *info)
{
    if (info->file_count == 0) {
        return NULL;
    }
    const char *name = info->files[0].name;
    const char *error = "there is not enough memory";
    struct process *process = process_create(name, text_length(name));
    if (process != NULL) {
        // The first program hands out the priorities of all others, and none of
        // them can be higher than its own.
        process_set_priority(process, PRIORITY_HIGHEST);
        error = load_and_start(process, info);
        if (error == NULL) {
            return process;
        }
        object_release((struct object *)process);
    }
    kprintf("Cannot start %s: %s\n", name, error);
    return NULL;
}
