// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

#include "thread.h"

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#include "arch.h"
#include "heap.h"
#include "lock.h"
#include "panic.h"
#include "process.h"

struct thread {
    const char *name;
    struct process *process; // NULL for a thread of the kernel.
    unsigned priority;
    struct thread *next; // In its queue. Each thread is in one at most.
    uint64_t wake_at;    // For sleeping threads, in milliseconds.
    void *stack;         // NULL for the first thread, which uses the initial one.
    void *position;      // In its stack, while it is not running.
    void *float_state;   // While it is not running. NULL for a thread of the kernel.
    thread_function *function;
    void *argument;
};

// Threads that could run but do not, one queue for each priority. Each bit in the
// second variable stands for a queue that is not empty.
static struct wait_queue ready[PRIORITIES];
static uint32_t ready_priorities;
_Static_assert(PRIORITIES <= 32, "too many priorities for the bits");

static struct thread *sleeping; // The first one to wake comes first.

static struct thread first_thread = {.name = "main", .priority = PRIORITY_NORMAL};

// Everything that each CPU core will need for itself.
static struct {
    struct thread *current;
    struct thread *ended; // Its memory can be freed as soon as another one runs.
} cpu = {.current = &first_thread};

static void append(struct wait_queue *queue, struct thread *thread)
{
    thread->next = NULL;
    if (queue->first == NULL) {
        queue->first = thread;
    } else {
        queue->last->next = thread;
    }
    queue->last = thread;
}

static void make_ready(struct thread *thread)
{
    append(&ready[thread->priority], thread);
    ready_priorities |= 1U << thread->priority;
}

static unsigned highest_ready(void)
{
    return 31U - (unsigned)__builtin_clz(ready_priorities);
}

// Removes and returns the thread that should run next.
static struct thread *take_next(void)
{
    kernel_check_lock();
    if (ready_priorities == 0) {
        panic("no thread can run");
    }
    unsigned p = highest_ready();
    struct thread *thread = ready[p].first;
    ready[p].first = thread->next;
    if (ready[p].first == NULL) {
        ready_priorities &= ~(1U << p);
    }
    return thread;
}

// A thread cannot free the stack it is running on, so the next one does it.
static void free_ended(void)
{
    struct thread *thread = cpu.ended;
    cpu.ended = NULL;
    if (thread != NULL && thread != &first_thread) {
        arch_stack_free(thread->stack);
        if (thread->process != NULL) {
            process_thread_ended(thread->process);
        }
        heap_free(thread->float_state);
        heap_free(thread);
    }
}

static void switch_to_next(void)
{
    struct thread *previous = cpu.current;
    struct thread *next = take_next();
    if (next == previous) {
        return;
    }
    cpu.current = next;
    arch_space_use(process_space(next->process));
    arch_user_set_stack(next->stack);
    if (previous->float_state != NULL) {
        arch_float_save(previous->float_state);
    }
    if (next->float_state != NULL) {
        arch_float_load(next->float_state);
    }
    arch_stack_switch(&previous->position, next->position);
    // Some time later, another thread has switched back to this one.
    free_ended();
}

// The first function on the stack of every new thread.
static _Noreturn void start(void)
{
    free_ended();
    cpu.current->function(cpu.current->argument);
    thread_exit();
}

static _Noreturn void idle(void *argument)
{
    (void)argument;
    for (;;) {
        kernel_wait_for_interrupt();
    }
}

void threads_init(void)
{
    if (!thread_create("idle", 0, idle, NULL)) {
        panic("not enough memory for the first threads");
    }
}

bool thread_create(const char *name, unsigned priority, thread_function *function,
                   void *argument)
{
    return thread_create_in(NULL, name, priority, function, argument);
}

bool thread_create_in(struct process *process, const char *name, unsigned priority,
                      thread_function *function, void *argument)
{
    if (priority >= PRIORITIES) {
        panic("this priority does not exist");
    }
    struct thread *thread = heap_allocate(sizeof(*thread));
    if (thread == NULL) {
        return false;
    }
    void *stack = arch_stack_create();
    void *float_state = process != NULL ? heap_allocate(ARCH_FLOAT_STATE_SIZE) : NULL;
    if (stack == NULL || (process != NULL && float_state == NULL)) {
        if (stack != NULL) {
            arch_stack_free(stack);
        }
        heap_free(float_state);
        heap_free(thread);
        return false;
    }
    if (float_state != NULL) {
        arch_float_prepare(float_state);
    }

    *thread = (struct thread){
        .name = name,
        .process = process,
        .priority = priority,
        .stack = stack,
        .position = arch_stack_prepare(stack, start),
        .float_state = float_state,
        .function = function,
        .argument = argument,
    };
    make_ready(thread);
    return true;
}

void thread_yield(void)
{
    make_ready(cpu.current);
    switch_to_next();
}

void thread_wait(struct wait_queue *queue)
{
    append(queue, cpu.current);
    switch_to_next();
}

void thread_wake(struct wait_queue *queue)
{
    kernel_check_lock();
    struct thread *thread = queue->first;
    queue->first = NULL;
    while (thread != NULL) {
        struct thread *next = thread->next;
        make_ready(thread);
        thread = next;
    }
}

void thread_sleep(uint64_t milliseconds)
{
    // One more, because the current millisecond has already begun.
    uint64_t now = arch_uptime_ms();
    uint64_t wake_at = now + milliseconds + 1;
    if (wake_at <= now) {
        wake_at = UINT64_MAX; // Too large for the variable, so practically forever.
    }
    cpu.current->wake_at = wake_at;

    struct thread **place = &sleeping;
    while (*place != NULL && (*place)->wake_at <= wake_at) {
        place = &(*place)->next;
    }
    cpu.current->next = *place;
    *place = cpu.current;
    switch_to_next();
}

void thread_timer(void)
{
    uint64_t now = arch_uptime_ms();
    while (sleeping != NULL && sleeping->wake_at <= now) {
        struct thread *thread = sleeping;
        sleeping = thread->next;
        make_ready(thread);
    }
    thread_yield();
}

void thread_check_priority(void)
{
    if (ready_priorities != 0 && highest_ready() > cpu.current->priority) {
        thread_yield();
    }
}

_Noreturn void thread_exit(void)
{
    cpu.ended = cpu.current;
    switch_to_next();
    panic("a thread continued after its end");
}

const char *thread_name(void)
{
    return cpu.current->name;
}

struct process *thread_process(void)
{
    return cpu.current->process;
}
