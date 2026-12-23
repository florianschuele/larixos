// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// The compiler may call these functions by itself, for example to clear or copy
// a large structure. Normally, the C library provides them.

#include <stddef.h>
#include <stdint.h>

// The static analysis expects <string.h> for these names, but this is where they
// are defined.
// NOLINTBEGIN(misc-include-cleaner)

void *memset(void *target, int value, size_t length);
void *memcpy(void *restrict target, const void *restrict source, size_t length);

void *memset(void *target, int value, size_t length)
{
    uint8_t *to = target;
    for (size_t i = 0; i < length; i++) {
        to[i] = (uint8_t)value;
    }
    return target;
}

void *memcpy(void *restrict target, const void *restrict source, size_t length)
{
    uint8_t *to = target;
    const uint8_t *from = source;
    for (size_t i = 0; i < length; i++) {
        to[i] = from[i];
    }
    return target;
}

// NOLINTEND(misc-include-cleaner)
