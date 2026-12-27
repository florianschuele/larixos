/* Copyright 2026 Florian Schuele */
/* SPDX-License-Identifier: Apache-2.0 */

/* Output. The functions of the printf family know the conversions d, i, u, x, X,
   o, c, s, p and %, but no numbers with a fraction. */

#ifndef LARIX_STDIO_H
#define LARIX_STDIO_H

#include <stddef.h>

/* Writes a text and the end of a line to the output. */
int puts(const char *line);

/* Writes one character to the output. */
int putchar(int character);

/* Gives a file or a directory another name. A file that has the new name already
   is replaced. */
int rename(const char *from, const char *to);

/* Writes a text as a format describes it: to the output, to an open file, or into
   a buffer of size bytes. Returns the length of the whole text, or -1. */
int printf(const char *format, ...) __attribute__((format(printf, 1, 2)));
int dprintf(int file, const char *format, ...) __attribute__((format(printf, 2, 3)));
int snprintf(char *buffer, size_t size, const char *format, ...)
    __attribute__((format(printf, 3, 4)));

#endif
