// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// Memory that programs can map, and share by giving each other handles. All
// functions need the kernel lock.

#ifndef LARIX_MEMORY_H
#define LARIX_MEMORY_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#include "object.h"

struct memory {
    struct object object;
    uint64_t physical; // In one piece.
    size_t pages;
    bool allocated; // Otherwise, it belongs to something else and is never freed.
    bool device;    // Registers of a device, which the kernel itself never accesses.
};

// Creates memory with one reference. It contains only zeros. Returns NULL if there
// is not enough.
struct memory *memory_create(size_t pages);

// The same for memory that already exists.
struct memory *memory_from(uint64_t physical, size_t pages);

// The same for the registers of a device.
struct memory *memory_from_device(uint64_t physical, size_t pages);

// Called when nothing refers to it any more.
void memory_destroy(struct memory *memory);

#endif
