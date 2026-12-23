// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// Runs several times at once and calls the same service. Every caller must get its
// own reply.

#include "larix.h"

int main(const void *argument)
{
    (void)argument;
    enum { ECHO = 1, CALLS = 5000 };
    static struct message message;

    message.size = 1;
    message.data[0] = ECHO_LABEL;
    call(ECHO, &message, TIME_FOREVER);
    uint8_t label = message.data[0];

    int errors = 0;
    for (uint32_t i = 0; i < CALLS; i++) {
        message.size = 8;
        message.data[0] = 0x80;
        message.data[1] = label;
        *(uint32_t *)(message.data + 4) = i;
        errors += call(ECHO, &message, TIME_FOREVER) != 0;
        errors += message.data[1] != label || *(uint32_t *)(message.data + 4) != i;
    }
    char text[] = "crowd 0: all replies are right\n";
    text[sizeof("crowd ") - 1] = (char)('0' + label);
    PRINT(errors == 0 ? text : "crowd: WRONG RESULT\n");
    return errors != 0;
}
