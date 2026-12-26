// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// The only C code of the C library (D13). Rust cannot define a function that takes
// any number of arguments, so the functions of the printf family start here. This
// file only takes their arguments apart: each one becomes a number of 64 bits. The
// Rust function larix_format reads the format once more and does all the rest.

#include <stdarg.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>

#define MOST_VALUES 16

// In lib/c/src/format.rs. Writes to a file, or into a buffer if there is one.
int larix_format(int file, char *buffer, size_t size, const char *format, const uint64_t *values,
                 size_t count);

// Goes through the format and takes one value for every place that asks for one.
// The format says how large each value is.
static size_t collect(const char *format, va_list arguments, uint64_t values[MOST_VALUES])
{
    size_t count = 0;
    for (const char *p = format; *p != 0 && count < MOST_VALUES; p++) {
        if (*p != '%') {
            continue;
        }
        p++;
        // Flags, width and precision. A star stands for a number among the arguments.
        while (*p == '-' || *p == '+' || *p == ' ' || *p == '#' || *p == '.' || *p == '*' ||
               (*p >= '0' && *p <= '9')) {
            if (*p == '*' && count < MOST_VALUES) {
                values[count++] = (uint64_t)(int64_t)va_arg(arguments, int);
            }
            p++;
        }
        int wide = 0;
        while (*p == 'l' || *p == 'z' || *p == 'j' || *p == 't' || *p == 'h') {
            wide |= *p != 'h';
            p++;
        }
        if (*p == 0 || count == MOST_VALUES) {
            break;
        }
        if (*p == '%') {
            continue;
        }
        if (*p == 's' || *p == 'p') {
            values[count++] = (uint64_t)(uintptr_t)va_arg(arguments, void *);
        } else if (wide) {
            values[count++] = (uint64_t)va_arg(arguments, long);
        } else if (*p == 'u' || *p == 'x' || *p == 'X' || *p == 'o') {
            values[count++] = va_arg(arguments, unsigned);
        } else {
            values[count++] = (uint64_t)(int64_t)va_arg(arguments, int);
        }
    }
    return count;
}

int printf(const char *format, ...)
{
    uint64_t values[MOST_VALUES];
    va_list arguments;
    va_start(arguments, format);
    size_t count = collect(format, arguments, values);
    va_end(arguments);
    return larix_format(1, NULL, 0, format, values, count);
}

int dprintf(int file, const char *format, ...)
{
    uint64_t values[MOST_VALUES];
    va_list arguments;
    va_start(arguments, format);
    size_t count = collect(format, arguments, values);
    va_end(arguments);
    return larix_format(file, NULL, 0, format, values, count);
}

int snprintf(char *buffer, size_t size, const char *format, ...)
{
    uint64_t values[MOST_VALUES];
    va_list arguments;
    va_start(arguments, format);
    size_t count = collect(format, arguments, values);
    va_end(arguments);
    static char nothing[1];
    return larix_format(-1, buffer != NULL ? buffer : nothing, buffer != NULL ? size : 0, format,
                        values, count);
}
