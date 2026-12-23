// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// Tries to do more than its handles allow.

#include "larix.h"

static int wrong;

static void expect(int64_t result, int64_t expected, const char *what)
{
    if (result != expected) {
        PRINT("rights: WRONG RESULT for ", what, "\n");
        wrong++;
    }
}

#define A 0x20000000ULL
#define B 0x30000000ULL

static void test_numbers(void)
{
    expect(close(HANDLE_SELF), ERROR_BAD_HANDLE, "closing itself");
    expect(close(5), ERROR_BAD_HANDLE, "closing an empty entry");
    expect(close(MOST_HANDLES), ERROR_BAD_HANDLE, "closing behind the table");
    expect(close(UINT64_MAX), ERROR_BAD_HANDLE, "closing an enormous number");
    expect(map(HANDLE_SELF, 5, A, MEMORY_READ), ERROR_BAD_HANDLE, "unknown memory");
    expect(map(5, 5, A, MEMORY_READ), ERROR_BAD_HANDLE, "unknown process");
    expect(create_memory(0), ERROR_BAD_ARGUMENT, "empty memory");
    expect(create_memory(LARGEST_MEMORY + 1), ERROR_BAD_ARGUMENT, "too much memory");
    expect(create_memory(UINT64_MAX), ERROR_BAD_ARGUMENT, "enormous memory");
    expect(system_call(12345, 0, 0, 0, 0), ERROR_UNKNOWN_CALL, "unknown call");
}

static void test_memory(uint64_t memory)
{
    expect(map(HANDLE_SELF, memory, A, MEMORY_WRITE), 0, "mapping");
    expect(map(HANDLE_SELF, memory, A, MEMORY_WRITE), ERROR_BAD_ADDRESS, "used address");
    expect(map(HANDLE_SELF, memory, A - 4096, MEMORY_READ), ERROR_BAD_ADDRESS, "overlap");
    expect(map(HANDLE_SELF, memory, B + 1, MEMORY_READ), ERROR_BAD_ADDRESS, "no page start");
    expect(map(HANDLE_SELF, memory, 0, MEMORY_READ), ERROR_BAD_ADDRESS, "address 0");
    expect(map(HANDLE_SELF, memory, 0xffffffff80000000, MEMORY_WRITE), ERROR_BAD_ADDRESS,
           "address of the kernel");
    expect(map(HANDLE_SELF, memory, 0x7fffffffe000, MEMORY_WRITE), ERROR_BAD_ADDRESS,
           "beyond the last address");
    expect(map(HANDLE_SELF, memory, B, 3), ERROR_BAD_ARGUMENT, "unknown rights");

    // The same memory at two addresses.
    volatile uint32_t *a = (volatile uint32_t *)A;
    volatile uint32_t *b = (volatile uint32_t *)B;
    expect(map(HANDLE_SELF, memory, B, MEMORY_READ), 0, "second mapping");
    expect(b[1500], 0, "empty memory");
    a[1500] = 1234;
    expect(b[1500], 1234, "shared memory");
    expect(unmap(HANDLE_SELF, B), 0, "unmapping");
    expect(unmap(HANDLE_SELF, B), ERROR_BAD_ADDRESS, "unmapping twice");
    expect(unmap(HANDLE_SELF, A + 4096), ERROR_BAD_ADDRESS, "unmapping a part");
    expect(a[1500], 1234, "the other mapping");
}

static void test_fewer_rights(uint64_t memory)
{
    int64_t weak = give(HANDLE_SELF, memory, RIGHT_READ, 0);
    expect(weak > 0, 1, "handle with fewer rights");
    expect(map(HANDLE_SELF, (uint64_t)weak, B, MEMORY_WRITE), ERROR_NO_RIGHT, "writing");
    expect(map(HANDLE_SELF, (uint64_t)weak, B, MEMORY_EXECUTE), ERROR_NO_RIGHT, "running");
    expect(map(HANDLE_SELF, (uint64_t)weak, B, MEMORY_READ), 0, "reading");
    expect(give(HANDLE_SELF, (uint64_t)weak, RIGHT_READ, 0), ERROR_NO_RIGHT, "giving");
    expect(give(HANDLE_SELF, memory, RIGHT_READ | RIGHT_CONTROL, 0), ERROR_NO_RIGHT,
           "giving more than there is");
    expect(give(HANDLE_SELF, memory, 1ULL << 40, 0), ERROR_NO_RIGHT, "giving unknown rights");
    expect(unmap(HANDLE_SELF, B), 0, "unmapping");
    expect(close((uint64_t)weak), 0, "closing");
}

static void test_process(uint64_t memory)
{
    expect(system_call(SYSCALL_PROCESS_CREATE, 0xffffffff80000000, 5, 0, 0), ERROR_BAD_ADDRESS,
           "name in the kernel");
    expect(system_call(SYSCALL_PROCESS_CREATE, A, 1000, 0, 0), ERROR_BAD_ARGUMENT, "long name");
    int64_t result = create_process("child");
    expect(result > 0, 1, "creating a process");
    uint64_t child = (uint64_t)result;

    expect(map(HANDLE_SELF, child, B, MEMORY_READ), ERROR_BAD_HANDLE, "process as memory");
    expect(map(memory, memory, B, MEMORY_READ), ERROR_BAD_HANDLE, "memory as process");
    expect(give(child, child, RIGHT_GIVE, 0), ERROR_WRONG_STATE, "process that keeps itself");
    expect(give(child, memory, RIGHT_READ, 0), 1, "giving memory");
    expect(wait(child), ERROR_WRONG_STATE, "waiting before the start");
    expect(wait(HANDLE_SELF), ERROR_WRONG_STATE, "waiting for itself");
    expect(start_process(child, A, 0, 0), ERROR_BAD_ADDRESS, "start without memory");
    expect(start_process(child, 0xffffffff80000000, 0, 0), ERROR_BAD_ADDRESS,
           "start in the kernel");
    expect(start_process(child, 0x8000000000000000, 0, 0), ERROR_BAD_ADDRESS,
           "start at an impossible address");

    // Jumps into memory full of zeros, which is no useful code.
    expect(map(child, memory, B, MEMORY_READ), 0, "mapping in the child");
    expect(start_process(child, B, 0, 0), 0, "starting");
    expect(start_process(child, B, 0, 0), ERROR_WRONG_STATE, "starting twice");
    expect(wait(child), PROCESS_CRASHED, "result of a crash");
    expect(wait(child), PROCESS_CRASHED, "waiting again");
    expect(map(child, memory, A, MEMORY_READ), ERROR_WRONG_STATE, "mapping after the end");
    expect(give(child, memory, RIGHT_READ, 0), ERROR_WRONG_STATE, "giving after the end");
    expect(close(child), 0, "closing");
}

// A program must not see what another one has left in memory.
static void test_old_content(void)
{
    volatile uint64_t *content = (volatile uint64_t *)B;
    uint64_t found = 0;
    for (int round = 0; round < 3; round++) {
        uint64_t memory = (uint64_t)create_memory(4096);
        expect(map(HANDLE_SELF, memory, B, MEMORY_WRITE), 0, "mapping");
        for (size_t i = 0; i < 512; i++) {
            found |= content[i];
            content[i] = 0x5555555555555555;
        }
        expect(unmap(HANDLE_SELF, B), 0, "unmapping");
        expect(close(memory), 0, "closing");
    }
    expect((int64_t)found, 0, "old content");
}

static void test_limits(void)
{
    static int64_t handles[MOST_HANDLES];
    int count = 0;
    while ((handles[count] = create_memory(1)) > 0) {
        count++;
    }
    expect(handles[count], ERROR_TABLE_FULL, "full table");
    expect(count, MOST_HANDLES - 2, "number of handles");
    for (int i = 0; i < count; i++) {
        expect(close((uint64_t)handles[i]), 0, "closing");
    }

    count = 0;
    while ((handles[count] = create_memory(LARGEST_MEMORY)) > 0) {
        count++;
    }
    expect(handles[count], ERROR_NO_MEMORY, "all memory");
    for (int i = 0; i < count; i++) {
        expect(close((uint64_t)handles[i]), 0, "closing");
    }
}

int main(const void *argument)
{
    (void)argument;
    test_numbers();
    int64_t memory = create_memory(5000);
    expect(memory, 1, "first handle");
    test_memory((uint64_t)memory);
    test_fewer_rights((uint64_t)memory);
    test_process((uint64_t)memory);
    test_old_content();
    test_limits();
    if (wrong == 0) {
        PRINT("rights: everything forbidden was refused\n");
    }

    // The processor must not remember the old mapping.
    volatile uint32_t *a = (volatile uint32_t *)A;
    a[0] = 1;
    unmap(HANDLE_SELF, A);
    a[0] = 2;
    PRINT("rights: NOT STOPPED\n");
    return 1;
}
