// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

#include "program.h"

#include <stddef.h>
#include <stdint.h>

#include "arch.h"
#include "boot.h"
#include "elf.h"
#include "kprintf.h"
#include "process.h"

enum { STACK_SIZE = 64 * 1024 };

static const char *load_and_start(struct process *process, const struct boot_file *file)
{
    uint64_t start;
    const char *error = elf_load(process, file->data, file->size, &start);
    if (error != NULL) {
        return error;
    }
    if (!process_add_memory(process, ARCH_USER_END - STACK_SIZE, STACK_SIZE,
                            MEMORY_WRITE)) {
        return "there is no memory for its stack";
    }
    if (!process_start(process, start, ARCH_USER_END)) {
        return "it cannot run at its start address, or there is not enough memory";
    }
    return NULL;
}

void program_start(const struct boot_file *file)
{
    const char *error = "there is not enough memory";
    struct process *process = process_create(file->name);
    if (process != NULL) {
        error = load_and_start(process, file);
        if (error == NULL) {
            return;
        }
        process_discard(process);
    }
    kprintf("Cannot start %s: %s\n", file->name, error);
}
