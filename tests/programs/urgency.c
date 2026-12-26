// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// Checks the priorities of processes. A process with a lower priority does not run
// as long as this program wants to run, and one with the same priority takes turns
// with it. No process can give another one a higher priority than it has itself.

#include <stdbool.h>

#include "larix.h"

// Where a child finds its code and its counter.
#define CODE 0x40000000ULL
#define DATA 0x50000000ULL

// Where this program sees the same memory.
#define WINDOW 0x20000000ULL
#define DATA_HERE 0x30000000ULL

// A child is too small for a compiler: it counts for as long as it runs.
__asm__(".pushsection .rodata\n"
        "code_first:\n"
        "1:  incq 0x50000000\n" // DATA
        "    jmp 1b\n"
        "code_last:\n"
        ".popsection\n");
extern const uint8_t code_first[], code_last[];

// The priority of this program, and the one of a child that has to wait for it. The
// program that starts this one has given it its own priority, the highest.
enum { OWN = PRIORITY_HIGHEST, LOWER = OWN - 1 };

static int wrong;

static void expect(int64_t result, int64_t expected, const char *what)
{
    if (result != expected) {
        PRINT("urgency: WRONG RESULT for ", what, "\n");
        wrong++;
    }
}

struct child {
    uint64_t process;
    volatile uint64_t *counter;
};

// Creates a process with the code above. Two can exist at the same time.
static struct child create(int number)
{
    uint64_t data_here = DATA_HERE + (uint64_t)number * 4096;
    struct child child = {.counter = (volatile uint64_t *)data_here};
    child.process = (uint64_t)create_process("child");

    uint64_t code = (uint64_t)create_memory(4096);
    bool ok = map(HANDLE_SELF, code, WINDOW, MEMORY_WRITE) == 0;
    for (size_t i = 0; ok && i < (size_t)(code_last - code_first); i++) {
        ((volatile uint8_t *)WINDOW)[i] = code_first[i];
    }
    ok = ok && unmap(HANDLE_SELF, WINDOW) == 0 &&
         map(child.process, code, CODE, MEMORY_EXECUTE) == 0;
    close(code);

    uint64_t data = (uint64_t)create_memory(4096);
    ok = ok && map(child.process, data, DATA, MEMORY_WRITE) == 0 &&
         map(HANDLE_SELF, data, data_here, MEMORY_WRITE) == 0;
    close(data);
    expect(ok, true, "creating a child");
    return child;
}

// Uses the CPU for this time without ever waiting. Returns how far a child has
// counted meanwhile.
static uint64_t work(const struct child *child, uint64_t time)
{
    uint64_t before = *child->counter;
    uint64_t end = now() + time;
    while (now() < end) {
    }
    return *child->counter - before;
}

int main(const void *argument)
{
    (void)argument;
    // Only priorities that exist, and none above the own one. This program has the
    // highest, so a child with a lower one tries to go above its own.
    struct child lower = create(0);
    expect(set_priority(lower.process, 0), ERROR_BAD_ARGUMENT, "the priority 0");
    expect(set_priority(lower.process, PRIORITY_HIGHEST + 1), ERROR_BAD_ARGUMENT,
           "a priority that does not exist");
    expect(set_priority(lower.process, LOWER), 0, "a lower priority");
    expect(start_process(lower.process, CODE, 0, 0), 0, "starting a child");
    expect(set_priority(lower.process, LOWER), ERROR_WRONG_STATE,
           "a priority after the start");

    // The child runs only while this program waits.
    expect(work(&lower, 100 * MILLISECOND) == 0, true,
           "a lower priority that has to wait");
    uint64_t before = *lower.counter;
    sleep(50 * MILLISECOND);
    expect(*lower.counter != before, true, "a lower priority while nobody else runs");
    expect(work(&lower, 100 * MILLISECOND) == 0, true,
           "a lower priority that has to wait again");

    // A child without a priority of its own gets the one of this program, and the
    // two take turns.
    struct child same = create(1);
    expect(start_process(same.process, CODE, 0, 0), 0, "starting a second child");
    expect(work(&same, 200 * MILLISECOND) != 0, true, "the same priority");
    expect(work(&lower, 100 * MILLISECOND) == 0, true,
           "a lower priority beside two higher ones");

    expect(end_process(same.process), 0, "ending the second child");
    expect(end_process(lower.process), 0, "ending the first child");
    expect(wait(same.process), PROCESS_ENDED, "the end of the second child");
    expect(wait(lower.process), PROCESS_ENDED, "the end of the first child");

    if (wrong == 0) {
        PRINT("urgency: lower priorities wait\n");
    }
    return wrong == 0 ? 0 : 1;
}
