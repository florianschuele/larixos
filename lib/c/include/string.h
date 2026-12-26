/* Copyright 2026 Florian Schuele */
/* SPDX-License-Identifier: Apache-2.0 */

/* Texts and plain memory. */

#ifndef LARIX_STRING_H
#define LARIX_STRING_H

#include <stddef.h>

size_t strlen(const char *text);
int strcmp(const char *first, const char *second);

void *memcpy(void *to, const void *from, size_t count);
void *memmove(void *to, const void *from, size_t count);
void *memset(void *memory, int value, size_t count);
int memcmp(const void *first, const void *second, size_t count);

#endif
