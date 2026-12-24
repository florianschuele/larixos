// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// Ends other processes while they run, sleep, or wait in the kernel for different
// reasons. None of them may run any further afterwards.

#include <stdbool.h>

#include "larix.h"

// Where a child finds its code and its data. The data starts with a message that is
// all zeros, and so is empty. Two numbers come after it.
#define CODE 0x40000000ULL
#define DATA 0x50000000ULL
#define STARTED 0x50000800ULL
#define COUNTER 0x50000808ULL

// Where this program sees the same memory.
#define WINDOW 0x20000000ULL
#define DATA_HERE 0x30000000ULL

// The children are too small for a compiler: each one tells that it has started,
// makes a single system call and then counts for as long as it runs. If it was ended
// in the call, it must never get that far. All of them are copied together, so they
// use no addresses of this program.
__asm__(".pushsection .rodata\n"
        ".macro started\n"
        "    incq 0x50000800\n" // STARTED
        ".endm\n"
        ".macro count_forever\n"
        "1:  incq 0x50000808\n" // COUNTER
        "    jmp 1b\n"
        ".endm\n"
        "code_first:\n"
        "code_count:\n"
        "    started\n"
        "    count_forever\n"
        "code_sleep:\n"
        "    started\n"
        "    movl $2, %eax\n" // SYSCALL_SLEEP
        "    movq $-1, %rdi\n"
        "    syscall\n"
        "    count_forever\n"
        "code_wait:\n"
        "    started\n"
        "    movl $10, %eax\n" // SYSCALL_PROCESS_WAIT
        "    movl $1, %edi\n"
        "    syscall\n"
        "    count_forever\n"
        "code_end_itself:\n"
        "    started\n"
        "    movl $11, %eax\n" // SYSCALL_PROCESS_END
        "    xorl %edi, %edi\n"
        "    syscall\n"
        "    count_forever\n"
        "code_call:\n"
        "    started\n"
        "    movl $13, %eax\n" // SYSCALL_CALL
        "    movl $1, %edi\n"
        "    movl $0x50000000, %esi\n" // DATA
        "    movq $-1, %rdx\n"
        "    syscall\n"
        "    count_forever\n"
        "code_receive:\n"
        "    started\n"
        "    movl $14, %eax\n" // SYSCALL_RECEIVE
        "    movl $1, %edi\n"
        "    movl $0x50000000, %esi\n"
        "    movq $-1, %rdx\n"
        "    syscall\n"
        "    count_forever\n"
        "code_last:\n"
        ".popsection\n");
extern const uint8_t code_first[], code_count[], code_sleep[], code_wait[],
    code_end_itself[], code_call[], code_receive[], code_last[];
_Static_assert(SYSCALL_SLEEP == 2 && SYSCALL_PROCESS_WAIT == 10 &&
                   SYSCALL_PROCESS_END == 11 && SYSCALL_CALL == 13 &&
                   SYSCALL_RECEIVE == 14 && HANDLE_SELF == 0,
               "the numbers in the code above are wrong");

static int wrong;

static void expect(int64_t result, int64_t expected, const char *what)
{
    if (result != expected) {
        PRINT("ender: WRONG RESULT for ", what, "\n");
        wrong++;
    }
}

struct child {
    uint64_t process;
    uint64_t data_here;
    volatile uint64_t *started;
    volatile uint64_t *counter;
};

// Creates a process with the code above. Two can exist at the same time.
static struct child create(int number)
{
    struct child child = {.data_here = DATA_HERE + (uint64_t)number * 4096};
    child.started = (volatile uint64_t *)(child.data_here + (STARTED - DATA));
    child.counter = (volatile uint64_t *)(child.data_here + (COUNTER - DATA));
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
         map(HANDLE_SELF, data, child.data_here, MEMORY_WRITE) == 0;
    close(data);
    expect(ok, true, "creating a child");
    return child;
}

static void start(const struct child *child, const uint8_t *code)
{
    uint64_t address = CODE + (uint64_t)(code - code_first);
    expect(start_process(child->process, address, 0, 0), 0, "starting a child");
}

// Waits until a child has changed a number. Many other programs run at the same time,
// so it can take a while until it is its turn.
static void wait_for_change(const volatile uint64_t *number, uint64_t old, const char *what)
{
    enum { TRIES = 2000 };
    for (int i = 0; i < TRIES && *number == old; i++) {
        sleep(5 * MILLISECOND);
    }
    expect(*number != old, true, what);
}

// Starts a child and waits until it has reached its system call. In rare cases it
// has not made the call yet. Then the test still has to pass.
static void start_and_wait(const struct child *child, const uint8_t *code)
{
    start(child, code);
    wait_for_change(child->started, 0, "a child that runs");
}

// For a child that was allowed to count before.
#define ANY_COUNT UINT64_MAX

// Ends a child and checks that it has not counted once more when it is gone.
static void end(const struct child *child, uint64_t expected_count, const char *what)
{
    expect(end_process(child->process), 0, what);
    uint64_t count = *child->counter;
    if (expected_count != ANY_COUNT) {
        expect((int64_t)count, (int64_t)expected_count, what);
    }
    expect(wait(child->process), PROCESS_ENDED, what);
    expect(*child->counter == count, true, what);
}

static void remove(const struct child *child)
{
    expect(unmap(HANDLE_SELF, child->data_here), 0, "unmapping the data of a child");
    expect(close(child->process), 0, "closing a child");
}

static void test_running(void)
{
    struct child child = create(0);
    start_and_wait(&child, code_count);
    end(&child, ANY_COUNT, "ending a child that runs");
    expect(end_process(child.process), 0, "ending it twice");
    expect(wait(child.process), PROCESS_ENDED, "waiting for it twice");
    remove(&child);

    // This one usually has not run a single time yet.
    child = create(0);
    start(&child, code_count);
    end(&child, ANY_COUNT, "ending a child right after its start");
    remove(&child);

    child = create(0);
    start(&child, code_end_itself);
    expect(wait(child.process), PROCESS_ENDED, "a child that ends itself");
    expect((int64_t)*child.counter, 0, "running after ending itself");
    remove(&child);
}

static void test_sleeping(void)
{
    struct child child = create(0);
    start_and_wait(&child, code_sleep);
    end(&child, 0, "ending a child that sleeps");
    remove(&child);
}

static void test_waiting(void)
{
    struct child runner = create(0);
    struct child waiter = create(1);
    start(&runner, code_count);
    expect(give(waiter.process, runner.process, RIGHT_CONTROL, 0), 1, "giving a process");
    start_and_wait(&waiter, code_wait);
    end(&waiter, 0, "ending a child that waits for a process");
    remove(&waiter);

    wait_for_change(runner.counter, *runner.counter, "the process it waited for");
    end(&runner, ANY_COUNT, "ending the process it waited for");
    remove(&runner);
}

static struct message message;

static void test_calling(void)
{
    uint64_t channel = (uint64_t)create_channel();

    // Nobody has received its call yet.
    struct child child = create(0);
    expect(give(child.process, channel, RIGHT_CALL, 0), 1, "giving a channel");
    start_and_wait(&child, code_call);
    end(&child, 0, "ending a child that calls");
    expect(receive(channel, &message, 0), ERROR_TIME_OVER, "call of an ended child");
    remove(&child);

    // This program has received it, but not answered.
    child = create(0);
    expect(give(child.process, channel, RIGHT_CALL, 0), 1, "giving a channel");
    start(&child, code_call);
    expect(receive(channel, &message, TIME_FOREVER), RECEIVED_CALL, "call of a child");
    end(&child, 0, "ending a child that waits for a reply");
    expect(reply(channel, message.caller, &message), ERROR_CALLER_GONE,
           "reply to an ended child");
    remove(&child);
    close(channel);
}

static void test_receiving(void)
{
    uint64_t channel = (uint64_t)create_channel();
    uint64_t client = (uint64_t)give(HANDLE_SELF, channel, RIGHT_CALL, 0);
    struct child child = create(0);
    expect(give(child.process, channel, RIGHT_RECEIVE, 0), 1, "giving a channel");
    close(channel); // Only the child can receive now.
    start_and_wait(&child, code_receive);
    end(&child, 0, "ending a child that receives");
    message.size = 0;
    message.handle_count = 0;
    expect(call(client, &message, TIME_FOREVER), ERROR_SERVICE_GONE,
           "calling an ended child");
    remove(&child);
    close(client);
}

static void test_wrong_calls(void)
{
    expect(end_process(40), ERROR_BAD_HANDLE, "ending nothing");
    uint64_t memory = (uint64_t)create_memory(1);
    expect(end_process(memory), ERROR_BAD_HANDLE, "ending memory");
    close(memory);

    struct child child = create(0);
    expect(end_process(child.process), ERROR_WRONG_STATE, "ending before the start");
    uint64_t weak = (uint64_t)give(HANDLE_SELF, child.process, RIGHT_GIVE, 0);
    start(&child, code_count);
    expect(end_process(weak), ERROR_NO_RIGHT, "ending without the right");
    close(weak);
    end(&child, ANY_COUNT, "ending with the right");
    remove(&child);
}

int main(const void *argument)
{
    (void)argument;
    test_running();
    test_sleeping();
    test_waiting();
    test_calling();
    test_receiving();
    test_wrong_calls();
    if (wrong == 0) {
        PRINT("ender: all children have ended\n");
    }
    return wrong != 0;
}
