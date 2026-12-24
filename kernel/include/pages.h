// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// Hands out physical memory in pages of 4 KiB. Everything else that needs memory
// is built on top of this.

#ifndef LARIX_PAGES_H
#define LARIX_PAGES_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#include "boot.h"

enum { PAGE_SIZE = 4096 };

// Collects the free memory of the machine.
void pages_init(const struct boot_info *info);

// Adds the memory that the boot loader has used. Nothing in it may be in use any
// more, in particular its page tables and its stack.
void pages_add_boot_data(const struct boot_info *info);

// Returns the physical address of connected pages, or 0 if there are not enough.
// Their content is left over from earlier use.
uint64_t pages_allocate(size_t count);

// Gives pages back. It may be only a part of what was allocated together. Stops
// the system if one of them is already free.
void pages_free(uint64_t physical, size_t count);

// Whether a part of these addresses is memory, or belongs to the firmware. What is
// left can only be the registers of devices.
bool pages_overlap_memory(uint64_t physical, uint64_t size);

// How many pages are free.
size_t pages_available(void);

// All memory is permanently mapped. Returns where the kernel can access a
// physical address. Works only for memory, not for device registers.
void *memory_at(uint64_t physical);

// The opposite of memory_at().
uint64_t memory_address(const void *memory);

#endif
