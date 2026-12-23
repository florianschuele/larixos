// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

#include "scancode.h"

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

enum {
    RELEASED = 0x80, // This bit is set when a key comes up.
    LEFT_SHIFT = 0x2a,
    RIGHT_SHIFT = 0x36,
    CAPS_LOCK = 0x3a,
    EXTENDED = 0xe0,
};

// The US layout. The codes follow the rows of the keyboard from left to right.
static const struct {
    uint8_t first_code;
    const char *normal;
    const char *with_shift;
} rows[] = {
    {0x02, "1234567890-=\b\t", "!@#$%^&*()_+\b\t"},
    {0x10, "qwertyuiop[]\n", "QWERTYUIOP{}\n"},
    {0x1e, "asdfghjkl;'`", "ASDFGHJKL:\"~"},
    {0x2b, "\\zxcvbnm,./", "|ZXCVBNM<>?"},
    {0x39, " ", " "},
};

static char character(uint8_t code, bool shift, bool caps_lock)
{
    for (size_t i = 0; i < sizeof(rows) / sizeof(rows[0]); i++) {
        uint8_t key = rows[i].first_code;
        for (size_t k = 0; rows[i].normal[k] != '\0'; k++, key++) {
            if (key != code) {
                continue;
            }
            char normal = rows[i].normal[k];
            // Caps lock only affects letters.
            bool is_letter = normal >= 'a' && normal <= 'z';
            if (caps_lock && is_letter) {
                shift = !shift;
            }
            const char *row = shift ? rows[i].with_shift : rows[i].normal;
            return row[k];
        }
    }
    return 0;
}

char scancode_decode(struct keyboard_state *state, uint8_t code)
{
    // Additional keys, such as the arrows, send this code first and then the one
    // of an older key. None of them is supported yet.
    if (code == EXTENDED) {
        state->extended = true;
        return 0;
    }
    if (state->extended) {
        state->extended = false;
        return 0;
    }

    bool down = (code & RELEASED) == 0;
    uint8_t key = code & (uint8_t)~RELEASED;
    switch (key) {
    case LEFT_SHIFT:
        state->left_shift = down;
        return 0;
    case RIGHT_SHIFT:
        state->right_shift = down;
        return 0;
    case CAPS_LOCK:
        if (down) {
            state->caps_lock = !state->caps_lock;
        }
        return 0;
    default:
        break;
    }
    if (!down) {
        return 0;
    }
    return character(key, state->left_shift || state->right_shift, state->caps_lock);
}
