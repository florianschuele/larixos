// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// Threads share the CPU. The one with the highest priority always runs, and
// threads with the same priority take turns. The timer ends each turn, unless the
// thread does so earlier.
//
// All functions here need the kernel lock. Other threads never run while it is
// held, except when the current one yields, waits, sleeps or ends. If something
// makes a more important thread ready, it runs as soon as the lock is released.

#ifndef LARIX_THREAD_H
#define LARIX_THREAD_H

#include <stdbool.h>
#include <stdint.h>

// From 1 to PRIORITIES - 1. A higher number is more urgent. 0 is for the thread
// that runs when nothing else can.
enum {
    PRIORITY_LOW = 8,
    PRIORITY_NORMAL = 16, // The thread that starts the kernel has this one.
    PRIORITY_HIGH = 24,
    PRIORITIES = 32,
};

typedef void thread_function(void *argument);

struct thread;
struct process;

// Threads that wait for the same event. All zeros means empty.
struct wait_queue {
    struct thread *first;
    struct thread *last;
};

// Without this, there must always be a thread that can run.
void threads_init(void);

// Creates a thread that calls the function and ends when it returns. In both
// moments, the thread holds the kernel lock. The name must stay valid. Returns
// false if there is not enough memory.
bool thread_create(const char *name, unsigned priority, thread_function *function,
                   void *argument);

// The same for a thread that belongs to a process, and so runs in its address space.
// Returns the thread, or NULL.
struct thread *thread_create_in(struct process *process, const char *name,
                                unsigned priority, thread_function *function,
                                void *argument);

// Tells the thread of a process to end. It stops waiting and sleeping, now and from
// now on, but it still has to leave the kernel by itself: only the thread knows what
// it has begun there and has to undo. The thread must not have ended yet.
void thread_end(struct thread *thread);

// Whether this was done to the current thread.
bool thread_ending(void);

// The process of the current thread, or NULL.
struct process *thread_process(void);

// Lets the other threads with the same priority run first.
void thread_yield(void);

// Called once by each further CPU core, on the stack on which it stays: from here
// on, what the core does is a thread that runs when there is nothing else to do.
void thread_join(void);

// Waits until another thread or an interrupt wakes the queue. The reason for
// waiting may be gone again by then, so callers check it in a loop:
//
//     while (nothing_to_do) {
//         thread_wait(&queue);
//     }
//
// Only for threads of the kernel. thread_end() cannot stop this.
void thread_wait(struct wait_queue *queue);

// The same until a certain time from thread_deadline(). Returns false if it has
// passed, or if the thread has to end. Then the caller gives up what it waited for.
bool thread_wait_until(struct wait_queue *queue, uint64_t time);

// Wakes all threads in the queue.
void thread_wake(struct wait_queue *queue);

// The same, but they run before all others with the same priority. This way, an answer
// does not have to wait until everyone else has had a turn.
void thread_wake_first(struct wait_queue *queue);

// Returns the time at which this many nanoseconds from now have passed for certain.
// For TIME_FOREVER, it is TIME_FOREVER.
uint64_t thread_deadline(uint64_t nanoseconds);

// Waits for at least this time, unless the thread has to end.
void thread_sleep(uint64_t nanoseconds);

// Ends the current thread.
_Noreturn void thread_exit(void);

// Called for each interrupt of the timer.
void thread_timer(void);

// Whether this CPU core has to handle the interrupt of the timer. One that has
// nothing to do leaves the time and the sleeping threads to the first core. This
// needs no kernel lock, so such a core does not hold up the others.
bool thread_needs_timer(void);

// Lets a more important thread run if there is one.
void thread_check_priority(void);

// The current thread.
struct thread *thread_current(void);

// How urgent a thread is now, and how urgent it is by itself. The two differ while
// another thread, which waits for it, lends it a higher priority.
unsigned thread_priority(const struct thread *thread);
unsigned thread_own_priority(const struct thread *thread);

// Changes how urgent a thread is from now on. If the current thread gets a lower
// priority, thread_check_priority() lets a more urgent one run.
void thread_set_priority(struct thread *thread, unsigned priority);

// A value that the code for channels keeps for a thread while it waits for a reply.
// NULL otherwise.
void thread_set_call(struct thread *thread, void *call);
void *thread_call(const struct thread *thread);

// Name of the current thread, for crash reports.
const char *thread_name(void);

#endif
