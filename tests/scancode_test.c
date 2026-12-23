// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// Feeds the decoder with the codes that a real keyboard sends.

#include <stdint.h>
#include <stdio.h>
#include <string.h>

#include "scancode.h"

static int failures;

static void check(const char *codes, size_t count, const char *expected, const char *what)
{
    struct keyboard_state state = {0};
    char text[64] = "";
    size_t length = 0;
    for (size_t i = 0; i < count; i++) {
        char c = scancode_decode(&state, (uint8_t)codes[i]);
        if (c != 0) {
            text[length++] = c;
        }
    }
    if (length != strlen(expected) || memcmp(text, expected, length) != 0) {
        printf("scancode test: wrong: %s: \"%s\"\n", what, text);
        failures++;
    }
}

#define CHECK(codes, expected, what) check(codes, sizeof(codes) - 1, expected, what)

int main(void)
{
    CHECK("\x1e\x9e\x30\xb0", "ab", "letters");
    CHECK("\x1e\x1e\x1e\x9e", "aaa", "holding a key");
    CHECK("\x02\x03\x0b\x0c\x0d", "120-=", "digits");
    CHECK("\x10\x19\x1a\x1b\x1c", "qp[]\n", "upper row");
    CHECK("\x27\x28\x29\x2b\x2c\x35\x39", ";'`\\z/ ", "right side");
    CHECK("\x0e\x0f", "\b\t", "backspace and tab");

    CHECK("\x2a\x1e\x9e\xaa\x1e", "Aa", "left shift");
    CHECK("\x36\x02\x28\xb6\x02", "!\"1", "right shift");
    CHECK("\x2a\x36\xaa\x1e\xb6\x1e", "Aa", "both shift keys");
    CHECK("\x3a\xba\x1e\x02\x2a\x1e\x02\xaa\x3a\xba\x1e", "A1a!a", "caps lock");

    // An arrow key, also with the extra shift codes that some keyboards add.
    CHECK("\xe0\x48\xe0\xc8\x1e", "a", "arrow key");
    CHECK("\xe0\x2a\xe0\x48\xe0\xc8\xe0\xaa\x1e", "a", "arrow key with extra codes");
    CHECK("\xe1\x1d\x45\xe1\x9d\xc5\x1e", "a", "pause key");
    CHECK("\x01\x3b\x1d\x38\x54\x7f\x00\xff\x1e", "a", "keys without a character");

    if (failures == 0) {
        printf("scancode test: passed\n");
    }
    return failures == 0 ? 0 : 1;
}
