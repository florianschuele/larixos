// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

#include "kprintf.h"

#include <stdarg.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#include "arch.h"
#include "screen.h"

// One size flag is enough for l, ll and z as long as this holds.
_Static_assert(sizeof(long) == sizeof(long long), "long is not 64 bits");
_Static_assert(sizeof(long) == sizeof(size_t), "size_t is not a long");

static void put(char c)
{
    // Terminals need a carriage return to go back to the start of the line.
    if (c == '\n') {
        arch_serial_put('\r');
    }
    arch_serial_put(c);
    screen_put(c);
}

static void put_padding(char c, size_t width, size_t used)
{
    for (; used < width; used++) {
        put(c);
    }
}

static void put_string(const char *text, size_t width)
{
    size_t length = 0;
    while (text[length] != '\0') {
        length++;
    }

    put_padding(' ', width, length);
    for (size_t i = 0; i < length; i++) {
        put(text[i]);
    }
}

struct number_format {
    unsigned base;
    size_t width;
    bool zeros;
};

static void put_number(uint64_t value, bool negative, struct number_format f)
{
    // The largest 64-bit number has 20 decimal digits. Dividing yields the
    // last digit first, so they are collected and then printed backwards.
    char digits[20];
    size_t count = 0;
    do {
        digits[count++] = "0123456789abcdef"[value % f.base];
        value /= f.base;
    } while (value != 0);

    size_t used = count + (negative ? 1 : 0);
    if (!f.zeros) {
        put_padding(' ', f.width, used);
    }
    if (negative) {
        put('-');
    }
    if (f.zeros) {
        put_padding('0', f.width, used);
    }
    while (count > 0) {
        put(digits[--count]);
    }
}

void kprintf(const char *format, ...)
{
    va_list args;
    va_start(args, format);

    for (const char *p = format; *p != '\0'; p++) {
        if (*p != '%') {
            put(*p);
            continue;
        }

        const char *start = p++;
        struct number_format f = {.base = 10, .width = 0, .zeros = false};
        bool is_long = false;

        if (*p == '0') {
            f.zeros = true;
            p++;
        }
        for (; *p >= '0' && *p <= '9'; p++) {
            f.width = f.width * 10 + (size_t)(*p - '0');
        }
        for (; *p == 'l' || *p == 'z'; p++) {
            is_long = true;
        }

        switch (*p) {
        case 'd':
        case 'i': {
            int64_t value = is_long ? va_arg(args, long) : va_arg(args, int);
            uint64_t magnitude = (uint64_t)value;
            // Negating as unsigned also works for the smallest number.
            put_number(value < 0 ? 0 - magnitude : magnitude, value < 0, f);
            break;
        }
        case 'x':
            f.base = 16;
            __attribute__((fallthrough));
        case 'u':
            put_number(is_long ? va_arg(args, unsigned long)
                               : va_arg(args, unsigned), false, f);
            break;
        case 'p':
            put_string("0x", 0);
            put_number((uintptr_t)va_arg(args, void *), false,
                       (struct number_format){.base = 16, .width = 16, .zeros = true});
            break;
        case 'c':
            put_padding(' ', f.width, 1);
            put((char)va_arg(args, int));
            break;
        case 's': {
            const char *text = va_arg(args, const char *);
            put_string(text != NULL ? text : "(null)", f.width);
            break;
        }
        case '%':
            put('%');
            break;
        default:
            // Unknown: print it as it stands. At the end of the string, step
            // back so that the loop sees the end.
            for (; start < p; start++) {
                put(*start);
            }
            if (*p == '\0') {
                p--;
            } else {
                put(*p);
            }
            break;
        }
    }

    va_end(args);
}
