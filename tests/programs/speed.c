// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// Sends a million messages, checks them, and measures how long they take. No other
// program runs at the same time.

#include "larix.h"

enum { ECHO = 1, ROUNDS = 10, CALLS = 50000 }; // A call and its reply are two messages.

int main(const void *argument)
{
    (void)argument;
    static struct message message;
    uint64_t best = UINT64_MAX;
    uint64_t errors = 0;

    for (uint64_t round = 0; round < ROUNDS; round++) {
        uint64_t before = now();
        for (uint64_t i = 0; i < CALLS; i++) {
            uint64_t value = (round * CALLS + i) << 8 | 0x80;
            message.size = 16;
            message.handle_count = 0;
            *(uint64_t *)message.data = value;
            errors += call(ECHO, &message, TIME_FOREVER) != 0;
            errors += *(uint64_t *)message.data != value;
        }
        uint64_t passed = now() - before;
        best = passed < best ? passed : best;
    }

    char a[NUMBER_LENGTH];
    char b[NUMBER_LENGTH];
    PRINT("speed: ", number_text(2ULL * ROUNDS * CALLS, a), " messages, ",
          number_text(errors, b), " errors\n");
    // The best round is the one that the computer has disturbed the least.
    PRINT("speed: ", number_text(best / CALLS, a),
          " ns for a call and its reply\n");
    return 0;
}
