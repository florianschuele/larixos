// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// One lock protects the whole kernel. Whoever holds it is never interrupted, so
// kernel code needs no other protection.
//
// The kernel starts with the lock held, and so does every thread. A thread
// releases it only while it runs code that does not use the kernel. Only then can
// interrupts occur and other threads take over.
//
// A CPU core blocks its interrupts while it holds the lock, and the other cores
// wait for it. They get it in the order in which they have asked (D18). The lock
// belongs to the core and not to the thread: it stays held when the core switches
// to another thread.

#ifndef LARIX_LOCK_H
#define LARIX_LOCK_H

#include <stdint.h>

void kernel_lock(void);
void kernel_unlock(void);

// Releases the lock for a moment in the middle of long work, so that interrupts can
// occur and a more urgent thread can run. Everything must be in a valid state, and
// can have changed afterwards. Only for threads, not while an interrupt is handled.
void kernel_pause(void);

// Releases the lock and sleeps until an interrupt has been handled.
void kernel_wait_for_interrupt(void);

// The same lock for the start and the end of an interrupt, where the CPU blocks
// and allows further interrupts by itself.
void kernel_lock_in_interrupt(void);
void kernel_unlock_in_interrupt(void);

// Returns the longest time for which the lock was held since the last question, in
// nanoseconds. No interrupt can occur and no other thread can run in this time.
uint64_t kernel_longest_hold(void);

// Stops the system if the lock is not held.
void kernel_check_lock(void);

#endif
