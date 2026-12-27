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
#include "syscall.h"

struct thread {
    const char *name;
    struct process *process; // NULL for a thread of the kernel.
    unsigned priority;     // Now. It can be higher than its own, see thread.h.
    unsigned own_priority;
    bool ready;            // In one of the queues of threads that could run.
    void *call;            // See thread_set_call().
    struct thread *next; // In its queue. Each thread is in one at most.
    struct wait_queue *waits_in; // NULL if it is ready, or only sleeps.
    // A thread that sleeps, or waits with a time limit, is also in the list of
    // sleeping threads.
    struct thread *next_sleeping;
    uint64_t wake_at; // In nanoseconds. 0 if it is not in that list.
    bool time_over;
    bool ending; // See thread_end().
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

static struct thread first_thread = {
    .name = "main", .priority = PRIORITY_NORMAL, .own_priority = PRIORITY_NORMAL};

// Everything that each CPU core will need for itself.
static struct {
    struct thread *current;
    struct thread *ended; // Its memory can be freed as soon as another one runs.
    uint64_t running_since; // When the current thread got the CPU, as arch_cycles().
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
    thread->ready = true;
    append(&ready[thread->priority], thread);
    ready_priorities |= 1U << thread->priority;
}

static void make_ready_first(struct thread *thread)
{
    struct wait_queue *queue = &ready[thread->priority];
    thread->ready = true;
    thread->next = queue->first;
    if (queue->first == NULL) {
        queue->last = thread;
    }
    queue->first = thread;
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
    thread->ready = false;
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
    // The time since the last switch goes to the process that has used it.
    uint64_t now = arch_cycles();
    if (previous->process != NULL) {
        process_add_time(previous->process, now - cpu.running_since);
    }
    cpu.running_since = now;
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
    return thread_create_in(NULL, name, priority, function, argument) != NULL;
}

struct thread *thread_create_in(struct process *process, const char *name,
                                unsigned priority, thread_function *function,
                                void *argument)
{
    if (priority >= PRIORITIES) {
        panic("this priority does not exist");
    }
    struct thread *thread = heap_allocate(sizeof(*thread));
    if (thread == NULL) {
        return NULL;
    }
    void *stack = arch_stack_create();
    void *float_state = process != NULL ? heap_allocate(ARCH_FLOAT_STATE_SIZE) : NULL;
    if (stack == NULL || (process != NULL && float_state == NULL)) {
        if (stack != NULL) {
            arch_stack_free(stack);
        }
        heap_free(float_state);
        heap_free(thread);
        return NULL;
    }
    if (float_state != NULL) {
        arch_float_prepare(float_state);
    }

    *thread = (struct thread){
        .name = name,
        .process = process,
        .priority = priority,
        .own_priority = priority,
        .stack = stack,
        .position = arch_stack_prepare(stack, start),
        .float_state = float_state,
        .function = function,
        .argument = argument,
    };
    make_ready(thread);
    return thread;
}

void thread_yield(void)
{
    make_ready(cpu.current);
    switch_to_next();
}

static void add_sleeping(struct thread *thread, uint64_t wake_at)
{
    struct thread **place = &sleeping;
    while (*place != NULL && (*place)->wake_at <= wake_at) {
        place = &(*place)->next_sleeping;
    }
    thread->wake_at = wake_at;
    thread->next_sleeping = *place;
    *place = thread;
}

static void remove_sleeping(struct thread *thread)
{
    if (thread->wake_at == 0) {
        return;
    }
    struct thread **place = &sleeping;
    while (*place != thread) {
        place = &(*place)->next_sleeping;
    }
    *place = thread->next_sleeping;
    thread->wake_at = 0;
}

static void remove_from_queue(struct thread *thread)
{
    struct wait_queue *queue = thread->waits_in;
    if (queue == NULL) {
        return;
    }
    struct thread *previous = NULL;
    for (struct thread *t = queue->first; t != thread; t = t->next) {
        previous = t;
    }
    if (previous == NULL) {
        queue->first = thread->next;
    } else {
        previous->next = thread->next;
    }
    if (queue->last == thread) {
        queue->last = previous;
    }
    thread->waits_in = NULL;
}

void thread_wait(struct wait_queue *queue)
{
    append(queue, cpu.current);
    cpu.current->waits_in = queue;
    switch_to_next();
}

bool thread_wait_until(struct wait_queue *queue, uint64_t time)
{
    struct thread *current = cpu.current;
    if (current->ending) {
        return false;
    }
    current->time_over = false;
    if (time != TIME_FOREVER) {
        if (time <= arch_uptime_ns()) {
            return false;
        }
        add_sleeping(current, time);
    }
    thread_wait(queue);
    return !current->time_over && !current->ending;
}

// Empties the queue and returns its first thread.
static struct thread *take_all(struct wait_queue *queue)
{
    kernel_check_lock();
    struct thread *first = queue->first;
    queue->first = NULL;
    return first;
}

void thread_wake(struct wait_queue *queue)
{
    struct thread *thread = take_all(queue);
    while (thread != NULL) {
        struct thread *next = thread->next;
        thread->waits_in = NULL;
        remove_sleeping(thread);
        make_ready(thread);
        thread = next;
    }
}

void thread_wake_first(struct wait_queue *queue)
{
    struct thread *thread = take_all(queue);
    while (thread != NULL) {
        struct thread *next = thread->next;
        thread->waits_in = NULL;
        remove_sleeping(thread);
        make_ready_first(thread);
        thread = next;
    }
}

uint64_t thread_deadline(uint64_t nanoseconds)
{
    // Asking for the time is slow, compared to everything else in a call.
    if (nanoseconds == TIME_FOREVER) {
        return TIME_FOREVER;
    }
    // The clock advances in steps, and the current one has already begun.
    enum { LARGEST_STEP = 1000 };
    uint64_t now = arch_uptime_ns() + LARGEST_STEP;
    return nanoseconds < TIME_FOREVER - now ? now + nanoseconds : TIME_FOREVER;
}

void thread_sleep(uint64_t nanoseconds)
{
    if (cpu.current->ending) {
        return;
    }
    add_sleeping(cpu.current, thread_deadline(nanoseconds));
    switch_to_next();
}

// With several cores, the thread could be running on another one at this moment. That
// core then has to be interrupted, so that it notices.
void thread_end(struct thread *thread)
{
    thread->ending = true;
    if (thread->waits_in == NULL && thread->wake_at == 0) {
        return; // It is ready or running.
    }
    remove_from_queue(thread);
    remove_sleeping(thread);
    make_ready(thread);
}

bool thread_ending(void)
{
    return cpu.current->ending;
}

void thread_timer(void)
{
    uint64_t now = arch_uptime_ns();
    while (sleeping != NULL && sleeping->wake_at <= now) {
        struct thread *thread = sleeping;
        remove_sleeping(thread);
        remove_from_queue(thread);
        thread->time_over = true;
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

struct thread *thread_current(void)
{
    return cpu.current;
}

unsigned thread_priority(const struct thread *thread)
{
    return thread->priority;
}

unsigned thread_own_priority(const struct thread *thread)
{
    return thread->own_priority;
}

void thread_set_priority(struct thread *thread, unsigned priority)
{
    if (priority == thread->priority) {
        return;
    }
    if (!thread->ready) {
        thread->priority = priority;
        return;
    }
    // It moves to the end of the queue for its new priority.
    struct wait_queue *queue = &ready[thread->priority];
    struct thread *previous = NULL;
    for (struct thread *t = queue->first; t != thread; t = t->next) {
        previous = t;
    }
    if (previous == NULL) {
        queue->first = thread->next;
    } else {
        previous->next = thread->next;
    }
    if (queue->last == thread) {
        queue->last = previous;
    }
    if (queue->first == NULL) {
        ready_priorities &= ~(1U << thread->priority);
    }
    thread->priority = priority;
    make_ready(thread);
}

void thread_set_call(struct thread *thread, void *call)
{
    thread->call = call;
}

void *thread_call(const struct thread *thread)
{
    return thread->call;
}

const char *thread_name(void)
{
    return cpu.current->name;
}

struct process *thread_process(void)
{
    return cpu.current->process;
}
