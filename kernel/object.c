// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

#include "object.h"

#include <stddef.h>
#include <stdint.h>

#include "memory.h"
#include "panic.h"
#include "process.h"
#include "syscall.h"

void object_keep(struct object *object)
{
    object->references++;
}

// Destroying a process releases the objects it refers to. That ends, because a
// process that has not started cannot refer to another one like it, and one that
// has ended refers to nothing.
// NOLINTNEXTLINE(misc-no-recursion)
void object_release(struct object *object)
{
    if (object->references == 0) {
        panic("an object was released too often");
    }
    object->references--;
    if (object->references > 0) {
        return;
    }
    switch (object->type) {
    case OBJECT_PROCESS:
        process_destroy((struct process *)object);
        break;
    case OBJECT_MEMORY:
        memory_destroy((struct memory *)object);
        break;
    }
}

int64_t handle_add(struct handle_table *table, struct object *object, uint32_t rights)
{
    // The first number stands for the process itself, see HANDLE_SELF.
    for (size_t i = HANDLE_SELF + 1; i < MOST_HANDLES; i++) {
        if (table->handles[i].object == NULL) {
            object_keep(object);
            table->handles[i] = (struct handle){.object = object, .rights = rights};
            return (int64_t)i;
        }
    }
    return ERROR_TABLE_FULL;
}

const struct handle *handle_find(const struct handle_table *table, uint64_t number)
{
    if (number >= MOST_HANDLES || table->handles[number].object == NULL) {
        return NULL;
    }
    return &table->handles[number];
}

// NOLINTNEXTLINE(misc-no-recursion): see object_release().
int64_t handle_remove(struct handle_table *table, uint64_t number)
{
    if (handle_find(table, number) == NULL) {
        return ERROR_BAD_HANDLE;
    }
    struct object *object = table->handles[number].object;
    table->handles[number].object = NULL;
    object_release(object);
    return 0;
}

// NOLINTNEXTLINE(misc-no-recursion): see object_release().
void handle_remove_all(struct handle_table *table)
{
    for (size_t i = 0; i < MOST_HANDLES; i++) {
        handle_remove(table, i);
    }
}
