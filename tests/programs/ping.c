// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// Tries out messages with the service "echo".

#include "larix.h"

enum { ECHO = 1, VICTIM = 2 };

static int wrong;

static void expect(int64_t result, int64_t expected, const char *what)
{
    if (result != expected) {
        PRINT("ping: WRONG RESULT for ", what, "\n");
        wrong++;
    }
}

static struct message message;

static int64_t ask(uint64_t channel, uint8_t what, uint64_t time_limit)
{
    message.size = 1;
    message.handle_count = 0;
    message.data[0] = what;
    return call(channel, &message, time_limit);
}

static void test_content(void)
{
    // Different sizes, at an address where the message covers two pages.
    static uint8_t space[3 * 4096];
    struct message *m = (struct message *)(((uintptr_t)space + 4095) / 4096 * 4096 + 3500);
    int64_t errors = 0;
    for (size_t size = 0; size <= LARGEST_MESSAGE; size++) {
        m->size = size;
        m->handle_count = 0;
        for (size_t i = 0; i < size; i++) {
            m->data[i] = (uint8_t)(i * 7 + size) | 0x80; // Not a request for the service.
        }
        errors += call(ECHO, m, TIME_FOREVER) != 0 || m->size != size;
        for (size_t i = 0; i < size; i++) {
            errors += m->data[i] != ((uint8_t)(i * 7 + size) | 0x80);
        }
    }
    expect(errors, 0, "content of messages");
    expect(ask(ECHO, ECHO_LABEL, TIME_FOREVER), 0, "asking for the label");
    expect(message.data[0], 77, "label");
}

static void test_wrong_messages(void)
{
    expect(call(9, &message, 0), ERROR_BAD_HANDLE, "unknown channel");
    expect(receive(ECHO, &message, 0), ERROR_NO_RIGHT, "receiving as a client");
    expect(reply(ECHO, 1, &message), ERROR_NO_RIGHT, "replying as a client");
    expect(notify(ECHO, 1), ERROR_NO_RIGHT, "notifying without the right");

    expect(call(ECHO, (struct message *)0xffffffff80000000, TIME_FOREVER),
           ERROR_BAD_ADDRESS, "message in the kernel");
    expect(call(ECHO, NULL, TIME_FOREVER), ERROR_BAD_ADDRESS, "message at address 0");
    message.size = LARGEST_MESSAGE + 1;
    message.handle_count = 0;
    expect(call(ECHO, &message, TIME_FOREVER), ERROR_BAD_ARGUMENT, "size");
    message.size = UINT64_MAX;
    expect(call(ECHO, &message, TIME_FOREVER), ERROR_BAD_ARGUMENT, "enormous size");
    message.size = 0;
    message.handle_count = MOST_PASSED_HANDLES + 1;
    expect(call(ECHO, &message, TIME_FOREVER), ERROR_BAD_ARGUMENT, "number of handles");
    message.handle_count = 1;
    message.handles[0].number = 40;
    message.handles[0].rights = RIGHT_READ;
    message.handles[0].label = 0;
    expect(call(ECHO, &message, TIME_FOREVER), ERROR_BAD_HANDLE, "passing nothing");
    message.handles[0].number = VICTIM;
    message.handles[0].rights = RIGHT_CALL;
    expect(call(ECHO, &message, TIME_FOREVER), ERROR_NO_RIGHT, "passing without the right");

    // The reply must not change memory that is only for reading.
    static const struct message constant = {.size = 1, .data = {0x80}};
    expect(call(ECHO, (struct message *)(uintptr_t)&constant, TIME_FOREVER),
           ERROR_BAD_ADDRESS, "reply into constants");
}

static void test_handles(void)
{
    volatile uint32_t *shared = (volatile uint32_t *)0x20000000;
    uint64_t memory = (uint64_t)create_memory(4096);
    expect(map(HANDLE_SELF, memory, 0x20000000, MEMORY_WRITE), 0, "mapping");
    for (uint32_t i = 0; i < 1024; i++) {
        shared[i] = i;
    }
    message.size = 1;
    message.data[0] = ECHO_MEMORY;
    message.handle_count = 1;
    message.handles[0].number = memory;
    message.handles[0].rights = RIGHT_READ | RIGHT_WRITE | RIGHT_GIVE;
    message.handles[0].label = 0;
    expect(call(ECHO, &message, TIME_FOREVER), 0, "passing memory");
    expect(message.data[0], 1, "service could use the memory");
    int64_t errors = 0;
    for (uint32_t i = 0; i < 1024; i++) {
        errors += shared[i] != 2 * i;
    }
    expect(errors, 0, "shared memory");

    uint64_t returned = message.handles[0].number;
    expect(returned != memory, 1, "new handle for the same memory");
    expect(map(HANDLE_SELF, returned, 0x28000000, MEMORY_WRITE), ERROR_NO_RIGHT,
           "fewer rights");
    expect(map(HANDLE_SELF, returned, 0x28000000, MEMORY_READ), 0, "reading");
    expect(*(volatile uint32_t *)0x28000004, 2, "the same memory");
    close(returned);
    close(memory);
}

static void test_notifications(void)
{
    uint64_t own = (uint64_t)create_channel();
    expect(receive(own, &message, 0), ERROR_TIME_OVER, "empty channel");
    message.size = 1;
    message.data[0] = ECHO_NOTIFY;
    message.handle_count = 1;
    message.handles[0].number = own;
    message.handles[0].rights = RIGHT_NOTIFY;
    message.handles[0].label = 0;
    expect(call(ECHO, &message, TIME_FOREVER), 0, "passing a channel");
    expect(receive(own, &message, TIME_FOREVER), RECEIVED_NOTIFICATION, "notification");
    expect((int64_t)message.bits, 1 << 3 | 1 << 5, "bits of two notifications");
    expect(receive(own, &message, 0), ERROR_TIME_OVER, "received only once");

    // Only who can receive chooses labels, even if a handle can be passed on.
    int64_t client = give(HANDLE_SELF, own, RIGHT_CALL | RIGHT_GIVE, 5);
    expect(client > 0, 1, "label chosen by the service");
    expect(give(HANDLE_SELF, (uint64_t)client, RIGHT_CALL, 6), ERROR_NO_RIGHT,
           "label chosen by a client");
    int64_t copy = give(HANDLE_SELF, (uint64_t)client, RIGHT_CALL, 0);
    expect(copy > 0, 1, "passing on without a new label");
    close((uint64_t)copy);
    close((uint64_t)client);
    close(own);
}

static void test_time_limits(void)
{
    uint64_t before = now();
    expect(ask(ECHO, ECHO_SILENT, 50 * MILLISECOND), ERROR_TIME_OVER, "silent service");
    uint64_t passed = now() - before;
    expect(passed >= 50 * MILLISECOND && passed < SECOND, 1, "length of the time limit");
    // The service answers after this program has stopped waiting.
    expect(ask(ECHO, ECHO_LATE, 20 * MILLISECOND), ERROR_TIME_OVER, "late service");
    expect(ask(ECHO, ECHO_LABEL, TIME_FOREVER), 0, "service after a late reply");
    expect(message.data[0], 77, "the right reply");
}

int main(const void *argument)
{
    (void)argument;
    test_content();
    test_wrong_messages();
    test_handles();
    test_notifications();
    test_time_limits();

    // The victim crashes while this program waits for its reply.
    expect(ask(VICTIM, ECHO_CRASH, TIME_FOREVER), ERROR_SERVICE_GONE, "crash");
    expect(ask(VICTIM, ECHO_LABEL, TIME_FOREVER), ERROR_SERVICE_GONE, "after the crash");
    if (wrong == 0) {
        PRINT("ping: all messages are right\n");
    }
    return wrong != 0;
}
