// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

#ifndef LARIX_X86_64_SCANCODE_H
#define LARIX_X86_64_SCANCODE_H

#include <stdbool.h>
#include <stdint.h>

// Which keys are held down or switched on. Starts with everything off.
struct keyboard_state {
    bool left_shift;
    bool right_shift;
    bool caps_lock;
    bool extended; // The next code belongs to an additional key.
};

// A keyboard sends one code when a key goes down and another one when it comes
// up. Returns the typed character, or 0 if there is none. Enter is '\n' and
// backspace is '\b'.
char scancode_decode(struct keyboard_state *state, uint8_t code);

#endif
