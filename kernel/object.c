// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

#include "object.h"

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#include "channel.h"
#include "device.h"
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
    case OBJECT_CHANNEL:
        channel_destroy((struct channel *)object);
        break;
    case OBJECT_PORTS:
        ports_destroy((struct ports *)object);
        break;
    case OBJECT_INTERRUPTS:
        interrupts_destroy((struct interrupts *)object);
        break;
    case OBJECT_DEVICE_MEMORY:
        device_memory_destroy((struct device_memory *)object);
        break;
    }
}

static bool can_receive(const struct handle *handle)
{
    return handle->object != NULL && handle->object->type == OBJECT_CHANNEL &&
           (handle->rights & RIGHT_RECEIVE) != 0;
}

int64_t handle_add(struct handle_table *table, const struct handle *handle)
{
    // The first number stands for the process itself, see HANDLE_SELF.
    for (size_t i = HANDLE_SELF + 1; i < MOST_HANDLES; i++) {
        if (table->handles[i].object == NULL) {
            object_keep(handle->object);
            table->handles[i] = *handle;
            if (can_receive(handle)) {
                channel_receiver_added((struct channel *)handle->object);
            }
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

int64_t handle_to_give(const struct handle_table *table, uint64_t number, uint64_t rights,
                       uint64_t label, struct handle *result)
{
    const struct handle *handle = handle_find(table, number);
    if (handle == NULL) {
        return ERROR_BAD_HANDLE;
    }
    if ((handle->rights & RIGHT_GIVE) == 0 || (rights & ~(uint64_t)handle->rights) != 0 ||
        (label != 0 && !can_receive(handle))) {
        return ERROR_NO_RIGHT;
    }
    *result = (struct handle){
        .object = handle->object,
        .rights = (uint32_t)rights,
        .label = label != 0 ? label : handle->label,
    };
    return 0;
}

// NOLINTNEXTLINE(misc-no-recursion): see object_release().
int64_t handle_remove(struct handle_table *table, uint64_t number)
{
    if (handle_find(table, number) == NULL) {
        return ERROR_BAD_HANDLE;
    }
    struct handle removed = table->handles[number];
    table->handles[number].object = NULL;
    if (can_receive(&removed)) {
        bool last = true;
        for (size_t i = 0; i < MOST_HANDLES; i++) {
            if (table->handles[i].object == removed.object &&
                can_receive(&table->handles[i])) {
                last = false;
            }
        }
        channel_receiver_removed((struct channel *)removed.object, table, last);
    }
    object_release(removed.object);
    return 0;
}

// NOLINTNEXTLINE(misc-no-recursion): see object_release().
void handle_remove_all(struct handle_table *table)
{
    for (size_t i = 0; i < MOST_HANDLES; i++) {
        handle_remove(table, i);
    }
}
