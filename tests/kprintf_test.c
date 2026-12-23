// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// Runs kprintf as a normal program and compares its output with printf from
// the C library.

#include <limits.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

#include "arch.h"
#include "kprintf.h"
#include "screen.h"

static char output[512];
static size_t output_length;
static int failures;

// Takes the place of the serial port.
void arch_serial_put(char c)
{
    if (output_length < sizeof(output) - 1) {
        output[output_length++] = c;
        output[output_length] = '\0';
    }
}

// The screen has its own test.
void screen_put(char c)
{
    (void)c;
}

static void check(const char *format, const char *expected)
{
    if (strcmp(output, expected) != 0) {
        printf("%s: expected \"%s\", got \"%s\"\n", format, expected, output);
        failures++;
    }
    output_length = 0;
    output[0] = '\0';
}

#define SAME_AS_PRINTF(...) \
    do { \
        char expected[sizeof(output)]; \
        snprintf(expected, sizeof(expected), __VA_ARGS__); \
        kprintf(__VA_ARGS__); \
        check(#__VA_ARGS__, expected); \
    } while (0)

int main(void)
{
    static const long numbers[] = {
        0, 1, -1, 9, 10, 255, 4096, INT_MAX, INT_MIN, UINT_MAX, LONG_MAX, LONG_MIN,
    };
    for (size_t i = 0; i < sizeof(numbers) / sizeof(numbers[0]); i++) {
        long n = numbers[i];
        SAME_AS_PRINTF("%d %i %u %x", (int)n, (int)n, (unsigned)n, (unsigned)n);
        SAME_AS_PRINTF("%ld %lu %lx", n, (unsigned long)n, (unsigned long)n);
        SAME_AS_PRINTF("%lld %llx %zu", (long long)n, (unsigned long long)n, (size_t)n);
        SAME_AS_PRINTF("[%8d] [%08d] [%1d]", (int)n, (int)n, (int)n);
        SAME_AS_PRINTF("[%20lx] [%016lx] [%30ld]", (unsigned long)n, (unsigned long)n, n);
    }

    SAME_AS_PRINTF("plain text");
    SAME_AS_PRINTF("%s|%10s|%2s|%s", "one", "two", "three", "");
    SAME_AS_PRINTF("%c%c [%3c] 100%%", 'o', 'k', 'x');

    // These differ from printf on purpose.
    kprintf("line\n");
    check("line end", "line\r\n");
    kprintf("%p", (void *)0x1234);
    check("%p", "0x0000000000001234");
    const char *volatile missing = NULL;
    kprintf("%s", missing);
    check("%s with NULL", "(null)");

    // Mistakes in the format must not read past its end. The compiler would
    // reject them, so they are hidden from it.
#pragma clang diagnostic ignored "-Wformat-security"
#pragma clang diagnostic ignored "-Wformat-nonliteral"
    static const char *const broken[] = {"%", "50%", "%08l", "%q", "%-5d"};
    for (size_t i = 0; i < sizeof(broken) / sizeof(broken[0]); i++) {
        const char *volatile format = broken[i];
        kprintf(format);
        check("broken format", broken[i]);
    }

    if (failures == 0) {
        printf("kprintf test: passed\n");
    }
    return failures == 0 ? 0 : 1;
}
