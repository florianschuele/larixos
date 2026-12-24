// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// A service that crashes while its first caller waits for the reply.

#include "larix.h"

int main(const void *argument)
{
    (void)argument;
    enum { CHANNEL = 1 };
    static struct message message;
    receive(CHANNEL, &message, TIME_FOREVER);
    *(volatile int *)0 = 1;
    return 0;
}
