// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// Ends other processes while they run, sleep, or wait in the kernel for different
// reasons. None of them may run any further afterwards. Also asks the kernel for
// notifications about processes that end, in whatever way.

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
        "code_exit:\n"
        "    started\n"
        "    xorl %eax, %eax\n" // SYSCALL_EXIT
        "    movl $7, %edi\n"
        "    syscall\n"
        "code_crash:\n"
        "    started\n"
        "    ud2\n" // Not an instruction.
        "code_call:\n"
        "    started\n"
        "    movl $14, %eax\n" // SYSCALL_CALL
        "    movl $1, %edi\n"
        "    movl $0x50000000, %esi\n" // DATA
        "    movq $-1, %rdx\n"
        "    syscall\n"
        "    count_forever\n"
        "code_receive:\n"
        "    started\n"
        "    movl $15, %eax\n" // SYSCALL_RECEIVE
        "    movl $1, %edi\n"
        "    movl $0x50000000, %esi\n"
        "    movq $-1, %rdx\n"
        "    syscall\n"
        "    count_forever\n"
        "code_create:\n"
        "    started\n"
        "1:  movl $4, %eax\n" // SYSCALL_MEMORY_CREATE
        "    movl $0x1000000, %edi\n" // LARGEST_MEMORY
        "    syscall\n"
        "    movq %rax, %rdi\n"
        "    movl $3, %eax\n" // SYSCALL_CLOSE
        "    syscall\n"
        "    jmp 1b\n"
        "code_map:\n"
        "    started\n"
        "    movl $4, %eax\n"
        "    movl $0x1000000, %edi\n"
        "    syscall\n"
        "    movq %rax, %r12\n"
        "1:  movl $5, %eax\n" // SYSCALL_MEMORY_MAP
        "    xorl %edi, %edi\n"
        "    movq %r12, %rsi\n"
        "    movl $0x60000000, %edx\n"
        "    movl $1, %r10d\n" // MEMORY_WRITE
        "    syscall\n"
        "    movl $6, %eax\n" // SYSCALL_MEMORY_UNMAP
        "    xorl %edi, %edi\n"
        "    movl $0x60000000, %esi\n"
        "    syscall\n"
        "    jmp 1b\n"
        "code_exit_soon:\n"
        "    started\n"
        "    movl $2, %eax\n"
        "    movl $3000000, %edi\n" // 3 ms
        "    syscall\n"
        "    xorl %eax, %eax\n"
        "    movl $7, %edi\n"
        "    syscall\n"
        "code_last:\n"
        ".popsection\n");
extern const uint8_t code_first[], code_count[], code_sleep[], code_wait[],
    code_end_itself[], code_exit[], code_crash[], code_call[], code_receive[],
    code_create[], code_map[], code_exit_soon[], code_last[];
_Static_assert(SYSCALL_CLOSE == 3 && SYSCALL_MEMORY_CREATE == 4 &&
                   SYSCALL_MEMORY_MAP == 5 && SYSCALL_MEMORY_UNMAP == 6 &&
                   MEMORY_WRITE == 1 && LARGEST_MEMORY == 0x1000000,
               "the numbers in the code above are wrong");
_Static_assert(SYSCALL_EXIT == 0 && SYSCALL_SLEEP == 2 && SYSCALL_PROCESS_WAIT == 10 &&
                   SYSCALL_PROCESS_END == 11 && SYSCALL_CALL == 14 &&
                   SYSCALL_RECEIVE == 15 && HANDLE_SELF == 0,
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

// Ends a child and checks that it does not count any more when it is gone. Until
// the wait is over, it can still be counting on another CPU core.
static void end(const struct child *child, uint64_t expected_count, const char *what)
{
    expect(end_process(child->process), 0, what);
    expect(wait(child->process), PROCESS_ENDED, what);
    uint64_t count = *child->counter;
    if (expected_count != ANY_COUNT) {
        expect((int64_t)count, (int64_t)expected_count, what);
    }
    sleep(10 * MILLISECOND);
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

// The kernel clears much memory in pieces, and other threads run in between. A child
// that is ended in such a moment must not lose the memory that it was creating. The
// test for lost pages checks that.
static void test_creating(void)
{
    for (int i = 0; i < 20; i++) {
        struct child child = create(0);
        start_and_wait(&child, code_create);
        sleep((uint64_t)(1 + i % 7) * MILLISECOND);
        end(&child, 0, "ending a child that creates memory");
        remove(&child);
    }
}

// The same for mapping and unmapping much memory, which also pause.
static void test_mapping(void)
{
    for (int i = 0; i < 20; i++) {
        struct child child = create(0);
        start_and_wait(&child, code_map);
        sleep((uint64_t)(1 + i % 7) * MILLISECOND);
        end(&child, 0, "ending a child that maps memory");
        remove(&child);
    }
}

// A child ends by itself while this program maps much memory into it, again and
// again. Each of these calls works or is refused, and nothing is left behind.
static void test_mapping_into(void)
{
    enum { ADDRESS = 0x60000000 };
    uint64_t memory = (uint64_t)create_memory(LARGEST_MEMORY);
    for (int i = 0; i < 10; i++) {
        struct child child = create(0);
        start_and_wait(&child, code_exit_soon);
        bool right = true;
        uint64_t until = now() + 10 * MILLISECOND;
        while (now() < until) {
            int64_t result = map(child.process, memory, ADDRESS, MEMORY_READ);
            right = right && (result == 0 || result == ERROR_WRONG_STATE);
            if (result == 0) {
                result = unmap(child.process, ADDRESS);
                right = right && (result == 0 || result == ERROR_BAD_ADDRESS);
            }
        }
        expect(right, true, "mapping into a child that ends");
        expect(wait(child.process), 7, "the end of that child");
        expect(map(child.process, memory, ADDRESS, MEMORY_READ), ERROR_WRONG_STATE,
               "mapping into a child that has ended");
        remove(&child);
    }
    close(memory);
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

// Receives notifications until all of these bits have arrived, and no others.
static void expect_bits(uint64_t channel, uint64_t bits, const char *what)
{
    uint64_t received = 0;
    while ((received & bits) != bits) {
        expect(receive(channel, &message, TIME_FOREVER), RECEIVED_NOTIFICATION, what);
        received |= message.bits;
    }
    expect(received == bits, true, what);
}

static void test_watching(void)
{
    uint64_t channel = (uint64_t)create_channel();

    // Three ways to end, and one notification for each.
    struct child child = create(0);
    expect(watch_process(child.process, channel, 1 << 4), 0, "watching before the start");
    start_and_wait(&child, code_count);
    expect(receive(channel, &message, 0), ERROR_TIME_OVER, "notification before the end");
    expect(end_process(child.process), 0, "ending a watched child");
    expect_bits(channel, 1 << 4, "notification about an ended child");
    expect(wait(child.process), PROCESS_ENDED, "result of an ended child");
    expect(watch_process(child.process, channel, 1 << 5), 0, "watching after the end");
    expect_bits(channel, 1 << 5, "notification about a child that had ended before");
    remove(&child);

    struct child leaving = create(0);
    struct child crashing = create(1);
    start(&leaving, code_exit);
    start(&crashing, code_crash);
    expect(watch_process(leaving.process, channel, 1 << 0), 0, "watching a child");
    expect(watch_process(crashing.process, channel, 1 << 1), 0, "watching two children");
    expect_bits(channel, 1 << 0 | 1 << 1, "notifications about two children");
    expect(wait(leaving.process), 7, "result of a child that has left");
    expect(wait(crashing.process), PROCESS_CRASHED, "result of a child that has crashed");
    remove(&leaving);
    remove(&crashing);

    // Only the last request counts.
    child = create(0);
    start_and_wait(&child, code_count);
    expect(watch_process(child.process, channel, 1 << 2), 0, "watching a child");
    expect(watch_process(child.process, channel, 1 << 3), 0, "watching it again");
    expect(end_process(child.process), 0, "ending a child that was watched twice");
    expect(wait(child.process), PROCESS_ENDED, "result of that child");
    expect_bits(channel, 1 << 3, "notification for the last request");
    expect(receive(channel, &message, 0), ERROR_TIME_OVER, "only one notification");
    remove(&child);

    // What is not allowed.
    child = create(0);
    uint64_t memory = (uint64_t)create_memory(1);
    uint64_t weak_process = (uint64_t)give(HANDLE_SELF, child.process, RIGHT_GIVE, 0);
    uint64_t weak_channel = (uint64_t)give(HANDLE_SELF, channel, RIGHT_CALL, 0);
    expect(watch_process(child.process, channel, 0), ERROR_BAD_ARGUMENT, "no bits");
    expect(watch_process(child.process, memory, 1), ERROR_BAD_HANDLE, "memory as channel");
    expect(watch_process(memory, channel, 1), ERROR_BAD_HANDLE, "memory as process");
    expect(watch_process(weak_process, channel, 1), ERROR_NO_RIGHT,
           "watching without the right");
    expect(watch_process(child.process, weak_channel, 1), ERROR_NO_RIGHT,
           "notifying without the right");
    close(weak_channel);
    close(weak_process);
    close(memory);

    // A child that never starts, and one whose notification nobody can receive.
    expect(watch_process(child.process, channel, 1), 0, "watching a child that never starts");
    remove(&child);
    child = create(0);
    start_and_wait(&child, code_count);
    expect(watch_process(child.process, channel, 1), 0, "watching a child");
    close(channel);
    end(&child, ANY_COUNT, "ending a child after its channel was closed");
    remove(&child);
}

int main(const void *argument)
{
    (void)argument;
    test_running();
    test_creating();
    test_mapping();
    test_mapping_into();
    test_sleeping();
    test_waiting();
    test_calling();
    test_receiving();
    test_wrong_calls();
    test_watching();
    if (wrong == 0) {
        PRINT("ender: all children have ended\n");
    }
    return wrong != 0;
}
