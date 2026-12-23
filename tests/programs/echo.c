// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// A service that sends back what it gets. The first byte of a message can ask for
// something else.

#include <stdbool.h>

#include "larix.h"

#define WINDOW 0x30000000ULL

static struct message message;

// Changes memory that the caller shares, and gives it back with fewer rights.
static void use_shared_memory(void)
{
    uint64_t memory = message.handles[0].number;
    volatile uint32_t *shared = (volatile uint32_t *)WINDOW;
    message.data[0] = 0;
    if (map(HANDLE_SELF, memory, WINDOW, MEMORY_WRITE) == 0) {
        for (size_t i = 0; i < 1024; i++) {
            shared[i] *= 2;
        }
        unmap(HANDLE_SELF, WINDOW);
        message.data[0] = 1;
    }
    message.handles[0].rights = RIGHT_READ;
}

int main(const void *argument)
{
    (void)argument;
    enum { CHANNEL = 1 };
    bool received = false;
    for (;;) {
        if (!received && receive(CHANNEL, &message, TIME_FOREVER) != RECEIVED_CALL) {
            continue;
        }
        received = false;
        uint64_t passed = message.handle_count > 0 ? message.handles[0].number : 0;
        switch (message.size > 0 ? message.data[0] : 0) {
        case ECHO_LABEL:
            message.data[0] = (uint8_t)message.label;
            break;
        case ECHO_MEMORY:
            use_shared_memory();
            break;
        case ECHO_NOTIFY:
            notify(passed, 1 << 3);
            notify(passed, 1 << 5);
            message.handle_count = 0;
            break;
        case ECHO_SILENT:
            continue; // The caller waits in vain.
        case ECHO_LATE:
            sleep(100 * MILLISECOND);
            message.data[0] = reply(CHANNEL, message.caller, &message) == ERROR_CALLER_GONE;
            continue;
        case ECHO_CRASH:
            *(volatile int *)0 = 1;
            break;
        case ECHO_END:
            message.size = 0;
            reply(CHANNEL, message.caller, &message);
            return 0;
        default:
            break;
        }
        if (passed != 0) {
            reply(CHANNEL, message.caller, &message);
            close(passed);
        } else {
            received = reply_and_receive(CHANNEL, message.caller, &message, &message) ==
                       RECEIVED_CALL;
        }
    }
}
