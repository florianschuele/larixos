// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// Threads share the CPU. The one with the highest priority always runs, and
// threads with the same priority take turns. The timer ends each turn, unless the
// thread does so earlier. All functions here need the kernel lock.

#ifndef LARIX_THREAD_H
#define LARIX_THREAD_H

#include <stdbool.h>

// From 0 to PRIORITIES - 1. A higher number is more urgent.
enum {
    PRIORITY_LOW = 8,
    PRIORITY_NORMAL = 16, // The thread that starts the kernel has this one.
    PRIORITY_HIGH = 24,
    PRIORITIES = 32,
};

typedef void thread_function(void *argument);

// Creates a thread that calls the function and ends when it returns. In both
// moments, the thread holds the kernel lock. It runs immediately if its priority
// is higher than that of the caller. The name must stay valid. Returns false if
// there is not enough memory.
bool thread_create(const char *name, unsigned priority, thread_function *function,
                   void *argument);

// Lets the other threads with the same priority run first.
void thread_yield(void);

// Ends the current thread.
_Noreturn void thread_exit(void);

// Name of the current thread, for crash reports.
const char *thread_name(void);

#endif
