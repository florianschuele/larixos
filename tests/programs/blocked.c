// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// Measures for how long the kernel blocks interrupts during its longest operations.
// In this time, even the most urgent thread has to wait.

#include "larix.h"

enum { ECHO = 1, ROUNDS = 5 };

#define ADDRESS 0x20000000ULL
#define CHILD_ADDRESS 0x40000000ULL

static uint64_t longest;

static void report(uint64_t time, const char *what)
{
    char number[NUMBER_LENGTH];
    PRINT("blocked: ", number_text(time, number), " ns for ", what, "\n");
    longest = time > longest ? time : longest;
}

static uint64_t smaller(uint64_t a, uint64_t b)
{
    return a < b ? a : b;
}

// The computer can stop the virtual machine at any time, which looks like a long
// operation. So everything is repeated, and the shortest result counts.
static void measure_memory(uint64_t size, const char *const names[4])
{
    uint64_t best[4] = {UINT64_MAX, UINT64_MAX, UINT64_MAX, UINT64_MAX};
    for (int round = 0; round < ROUNDS; round++) {
        longest_block();
        uint64_t memory = (uint64_t)create_memory(size);
        best[0] = smaller(best[0], longest_block());
        map(HANDLE_SELF, memory, ADDRESS, MEMORY_WRITE);
        best[1] = smaller(best[1], longest_block());
        unmap(HANDLE_SELF, ADDRESS);
        best[2] = smaller(best[2], longest_block());
        close(memory);
        best[3] = smaller(best[3], longest_block());
    }
    for (int i = 0; i < 4; i++) {
        report(best[i], names[i]);
    }
}

// Starts a process that has mapped memory many times, and returns the longest time
// until its end.
static uint64_t run_child(uint64_t memory, uint64_t mappings, uint64_t start)
{
    uint64_t child = (uint64_t)create_process("child");
    for (uint64_t i = 0; i < mappings; i++) {
        map(child, memory, CHILD_ADDRESS + i * LARGEST_MEMORY, MEMORY_EXECUTE);
    }
    longest_block();
    start_process(child, CHILD_ADDRESS + start, 0, 0);
    wait(child);
    uint64_t time = longest_block();
    close(child);
    return time;
}

static void measure_end(void)
{
    // The instructions for SYSCALL_EXIT: clear eax and edi, then syscall.
    static const uint8_t exit_code[] = {0x31, 0xc0, 0x31, 0xff, 0x0f, 0x05};
    _Static_assert(SYSCALL_EXIT == 0, "the instructions are wrong");

    uint64_t memory = (uint64_t)create_memory(LARGEST_MEMORY);
    map(HANDLE_SELF, memory, ADDRESS, MEMORY_WRITE);
    for (size_t i = 0; i < sizeof(exit_code); i++) {
        ((volatile uint8_t *)ADDRESS)[i] = exit_code[i];
    }
    uint64_t end = UINT64_MAX;
    uint64_t crash = UINT64_MAX;
    for (int round = 0; round < ROUNDS; round++) {
        end = smaller(end, run_child(memory, 32, 0));
        // Behind these instructions, there are only zeros, which crash.
        crash = smaller(crash, run_child(memory, 1, 4096));
    }
    unmap(HANDLE_SELF, ADDRESS);
    close(memory);
    report(end, "the end of a process with 512 MiB of mappings");
    report(crash, "the report about a crash");
}

static void measure_messages(void)
{
    static struct message message;
    uint64_t best = UINT64_MAX;
    for (int round = 0; round < ROUNDS; round++) {
        longest_block();
        for (int i = 0; i < 100; i++) {
            message.size = LARGEST_MESSAGE;
            message.handle_count = 0;
            message.data[0] = 0x80;
            call(ECHO, &message, TIME_FOREVER);
        }
        best = smaller(best, longest_block());
    }
    report(best, "the largest message");
}

static void measure_print(void)
{
    static char line[LONGEST_PRINT];
    for (size_t i = 0; i < sizeof(line); i++) {
        line[i] = '.';
    }
    line[sizeof(line) - 1] = '\n';
    longest_block();
    system_call(SYSCALL_PRINT, (uintptr_t)line, sizeof(line), 0, 0);
    report(longest_block(), "printing the longest text");
}

int main(const void *argument)
{
    (void)argument;
    static const char *const small[] = {
        "creating 4 KiB of memory", "mapping it", "unmapping it", "freeing it",
    };
    static const char *const large[] = {
        "creating 16 MiB of memory", "mapping it", "unmapping it", "freeing it",
    };
    measure_messages();
    measure_memory(4096, small);
    measure_memory(LARGEST_MEMORY, large);
    measure_end();
    measure_print();
    char number[NUMBER_LENGTH];
    PRINT("blocked: ", number_text(longest, number), " ns at most\n");
    return 0;
}
