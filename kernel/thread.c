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

struct thread {
    const char *name;
    unsigned priority;
    struct thread *next; // In its queue.
    void *stack;         // NULL for the first thread, which uses the initial one.
    void *position;      // In its stack, while it is not running.
    thread_function *function;
    void *argument;
};

// Threads that could run but do not, one queue for each priority. Each bit in
// "waiting" stands for a queue that is not empty.
static struct {
    struct thread *first;
    struct thread *last;
} queues[PRIORITIES];
static uint32_t waiting;
_Static_assert(PRIORITIES <= 32, "too many priorities for the bits");

static struct thread first_thread = {.name = "main", .priority = PRIORITY_NORMAL};

// Everything that each CPU core will need for itself.
static struct {
    struct thread *current;
    struct thread *ended; // Its memory can be freed as soon as another one runs.
} cpu = {.current = &first_thread};

static void add_to_queue(struct thread *thread)
{
    unsigned p = thread->priority;
    thread->next = NULL;
    if (queues[p].first == NULL) {
        queues[p].first = thread;
    } else {
        queues[p].last->next = thread;
    }
    queues[p].last = thread;
    waiting |= 1U << p;
}

// Removes and returns the thread that should run next. There must be one.
static struct thread *take_next(void)
{
    kernel_check_lock();
    if (waiting == 0) {
        panic("no thread can run");
    }
    unsigned p = 31U - (unsigned)__builtin_clz(waiting);
    struct thread *thread = queues[p].first;
    queues[p].first = thread->next;
    if (queues[p].first == NULL) {
        waiting &= ~(1U << p);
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
        heap_free(thread);
    }
}

static void switch_to(struct thread *next)
{
    struct thread *previous = cpu.current;
    cpu.current = next;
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

bool thread_create(const char *name, unsigned priority, thread_function *function,
                   void *argument)
{
    if (priority >= PRIORITIES) {
        panic("this priority does not exist");
    }
    struct thread *thread = heap_allocate(sizeof(*thread));
    if (thread == NULL) {
        return false;
    }
    void *stack = arch_stack_create();
    if (stack == NULL) {
        heap_free(thread);
        return false;
    }

    *thread = (struct thread){
        .name = name,
        .priority = priority,
        .stack = stack,
        .position = arch_stack_prepare(stack, start),
        .function = function,
        .argument = argument,
    };
    add_to_queue(thread);
    if (priority > cpu.current->priority) {
        thread_yield();
    }
    return true;
}

void thread_yield(void)
{
    add_to_queue(cpu.current);
    struct thread *next = take_next();
    if (next != cpu.current) {
        switch_to(next);
    }
}

_Noreturn void thread_exit(void)
{
    cpu.ended = cpu.current;
    switch_to(take_next());
    panic("a thread continued after its end");
}

const char *thread_name(void)
{
    return cpu.current->name;
}
