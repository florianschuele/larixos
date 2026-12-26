// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// Checks that a service is as urgent as its most urgent caller. A service answers
// the more urgent caller first. A caller lends its priority to the service that it
// waits for, and through that one to the service behind it, so that a busy program
// in between cannot hold the caller up. Afterwards, the services are as urgent as
// before.

#include <stdbool.h>

#include "larix.h"

// Where a child finds its code and its data. The data starts with a message that is
// all zeros, and so is empty. A number comes after it.
#define CODE 0x40000000ULL
#define DATA 0x50000000ULL
#define NUMBER 0x50000800ULL

// Where this program sees the same memory.
#define WINDOW 0x20000000ULL
#define DATA_HERE 0x30000000ULL

// The children are too small for a compiler. All of them are copied together, so
// they use no addresses of this program.
__asm__(".pushsection .rodata\n"
        ".macro receive_first\n"
        "    movl $15, %eax\n" // SYSCALL_RECEIVE
        "    movl $1, %edi\n"
        "    movl $0x50000000, %esi\n" // DATA
        "    movq $-1, %rdx\n"
        "    syscall\n"
        ".endm\n"
        "code_first:\n"
        // Counts for as long as it runs.
        "code_busy:\n"
        "1:  incq 0x50000800\n" // NUMBER
        "    jmp 1b\n"
        // A service that counts its requests and needs 50 ms for each one.
        "code_slow:\n"
        "    receive_first\n"
        "1:  incq 0x50000800\n"
        "    movl $2, %eax\n" // SYSCALL_SLEEP
        "    movl $50000000, %edi\n"
        "    syscall\n"
        "    movl $17, %eax\n" // SYSCALL_REPLY_AND_RECEIVE
        "    movl $1, %edi\n"
        "    movq 0x50000008, %rsi\n" // The caller, from the message.
        "    movl $0x50000000, %edx\n"
        "    movl $0x50000000, %r10d\n"
        "    syscall\n"
        "    jmp 1b\n"
        // A service that asks the service behind its second handle for each request.
        // The reply to that call replaces the message, so it remembers the caller.
        "code_middle:\n"
        "    receive_first\n"
        "1:  movq 0x50000008, %r12\n"
        "    movl $14, %eax\n" // SYSCALL_CALL
        "    movl $2, %edi\n"
        "    movl $0x50000000, %esi\n"
        "    movq $-1, %rdx\n"
        "    syscall\n"
        "    movl $17, %eax\n"
        "    movl $1, %edi\n"
        "    movq %r12, %rsi\n"
        "    movl $0x50000000, %edx\n"
        "    movl $0x50000000, %r10d\n"
        "    syscall\n"
        "    jmp 1b\n"
        // Calls a service, notes the time of the reply and does nothing any more.
        "code_caller:\n"
        "    movl $14, %eax\n"
        "    movl $1, %edi\n"
        "    movl $0x50000000, %esi\n"
        "    movq $-1, %rdx\n"
        "    syscall\n"
        "    movl $29, %eax\n" // SYSCALL_TIME
        "    syscall\n"
        "    movq %rax, 0x50000800\n"
        "    movl $2, %eax\n"
        "    movq $-1, %rdi\n"
        "    syscall\n"
        "code_last:\n"
        ".popsection\n");
extern const uint8_t code_first[], code_busy[], code_slow[], code_middle[], code_caller[],
    code_last[];
_Static_assert(SYSCALL_SLEEP == 2 && SYSCALL_CALL == 14 && SYSCALL_RECEIVE == 15 &&
                   SYSCALL_REPLY_AND_RECEIVE == 17 && SYSCALL_TIME == 29 &&
                   offsetof(struct message, caller) == 8,
               "the numbers in the code above are wrong");

// This program has the highest priority. A busy program is more urgent than the
// services and less urgent than this program.
enum { SLOW = 5, MIDDLE = 6, LOW = 7, HIGH = 9, BUSY = 10 };

static int wrong;

static void expect(int64_t result, int64_t expected, const char *what)
{
    if (result != expected) {
        PRINT("lending: WRONG RESULT for ", what, "\n");
        wrong++;
    }
}

struct child {
    uint64_t process;
    volatile uint64_t *number;
};

// Creates a process with the code above and a priority. Each one needs a number of
// its own.
static struct child create(int number, uint64_t priority)
{
    uint64_t data_here = DATA_HERE + (uint64_t)number * 4096;
    struct child child = {.number = (volatile uint64_t *)(data_here + (NUMBER - DATA))};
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
    ok = ok && set_priority(child.process, priority) == 0;
    expect(ok, true, "creating a child");
    return child;
}

static void start(const struct child *child, const uint8_t *code)
{
    uint64_t address = CODE + (uint64_t)(code - code_first);
    expect(start_process(child->process, address, 0, 0), 0, "starting a child");
    // Until it waits in its first system call.
    sleep(20 * MILLISECOND);
}

static void end(const struct child *child)
{
    expect(end_process(child->process), 0, "ending a child");
    expect(wait(child->process), PROCESS_ENDED, "the end of a child");
}

static struct message message;

int main(const void *argument)
{
    (void)argument;
    uint64_t behind = (uint64_t)create_channel();
    uint64_t front = (uint64_t)create_channel();

    // Two callers wait before the service runs for the first time. The less urgent
    // one has called first, and the more urgent one gets its reply first.
    struct child slow = create(0, SLOW);
    expect(give(slow.process, behind, RIGHT_RECEIVE, 0), 1, "giving a channel");
    struct child low = create(1, LOW);
    expect(give(low.process, behind, RIGHT_CALL, 0), 1, "giving a channel");
    start(&low, code_caller);
    struct child high = create(2, HIGH);
    expect(give(high.process, behind, RIGHT_CALL, 0), 1, "giving a channel");
    start(&high, code_caller);
    start(&slow, code_slow);
    sleep(300 * MILLISECOND);
    expect(*high.number != 0 && *low.number != 0, true, "replies for both callers");
    expect(*high.number < *low.number, true, "the more urgent caller first");
    end(&low);
    end(&high);

    // A caller waits for the service in the middle, which waits for the slow one.
    // Then a busy program starts, which is more urgent than all three.
    struct child middle = create(3, MIDDLE);
    expect(give(middle.process, front, RIGHT_RECEIVE, 0), 1, "giving a channel");
    expect(give(middle.process, behind, RIGHT_CALL, 0), 2, "giving a second channel");
    start(&middle, code_middle);
    struct child waiting = create(4, LOW);
    expect(give(waiting.process, front, RIGHT_CALL, 0), 1, "giving a channel");
    start(&waiting, code_caller);
    struct child busy = create(5, BUSY);
    start(&busy, code_busy);

    // This program lends its priority to both services, so its call gets through.
    uint64_t before = now();
    expect(call(front, &message, 2 * SECOND), 0, "a call through two services");
    expect(now() - before < SECOND, true, "the time of that call");

    // Now nothing is lent any more. A notification wakes the service in the middle,
    // but the busy program is more urgent again. Without it, the service runs and
    // asks the slow one, which counts that.
    uint64_t served = *slow.number;
    expect(notify(front, 1), 0, "a notification");
    sleep(200 * MILLISECOND);
    expect(*slow.number == served, true, "a priority that was given back");
    end(&busy);
    sleep(200 * MILLISECOND);
    expect(*slow.number != served, true, "the service without the busy program");

    end(&waiting);
    end(&middle);
    end(&slow);
    if (wrong == 0) {
        PRINT("lending: services are as urgent as their callers\n");
    }
    return wrong != 0;
}
