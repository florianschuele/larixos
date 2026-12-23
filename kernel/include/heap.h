// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// Memory for small objects of the kernel.

#ifndef LARIX_HEAP_H
#define LARIX_HEAP_H

#include <stddef.h>

// The largest object. Anything larger gets whole pages from pages_allocate().
enum { HEAP_LARGEST = 2016 };

// Returns memory in which all bytes are 0, or NULL if none is left. The address
// is a multiple of 16.
void *heap_allocate(size_t size);

// Gives memory back. Stops the system if it is already free or never came from
// heap_allocate(). NULL is allowed and does nothing.
void heap_free(void *memory);

#endif
