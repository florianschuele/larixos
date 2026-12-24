// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// Everything that a program can have a handle for is an object. It exists as long
// as something refers to it. All functions need the kernel lock.

#ifndef LARIX_OBJECT_H
#define LARIX_OBJECT_H

#include <stddef.h>
#include <stdint.h>

#include "syscall.h"

enum object_type {
    OBJECT_PROCESS,
    OBJECT_MEMORY,
    OBJECT_CHANNEL,
    OBJECT_PORTS,
    OBJECT_INTERRUPTS,
    OBJECT_DEVICE_MEMORY,
};

// The first member of every object.
struct object {
    enum object_type type;
    size_t references;
};

// Adds and removes a reference. Without the last one, the object is destroyed.
void object_keep(struct object *object);
void object_release(struct object *object);

struct handle {
    struct object *object; // NULL if the entry is not in use.
    uint32_t rights;
    uint64_t label;
};

struct handle_table {
    struct handle handles[MOST_HANDLES];
};

// Adds an entry and a reference to its object. Returns its number or
// ERROR_TABLE_FULL.
int64_t handle_add(struct handle_table *table, const struct handle *handle);

// Returns the entry, or NULL if there is none with this number.
const struct handle *handle_find(const struct handle_table *table, uint64_t number);

// Checks whether the owner of the table can give a handle to others with these rights
// and this label. Returns 0 and the entry for the other table, or an error.
int64_t handle_to_give(const struct handle_table *table, uint64_t number, uint64_t rights,
                       uint64_t label, struct handle *result);

// Removes an entry and its reference. Returns 0 or ERROR_BAD_HANDLE.
int64_t handle_remove(struct handle_table *table, uint64_t number);
void handle_remove_all(struct handle_table *table);

#endif
