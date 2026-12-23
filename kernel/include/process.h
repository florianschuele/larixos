// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// A process is an address space with threads that run in it, without access to
// the kernel or to other processes. All functions need the kernel lock.

#ifndef LARIX_PROCESS_H
#define LARIX_PROCESS_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

// What a program may do with its memory, in addition to reading it. Both at once
// is not possible.
enum memory_rights {
    MEMORY_READ,
    MEMORY_WRITE,
    MEMORY_EXECUTE,
};

struct process;

// Creates an empty process. The name must stay valid. Returns NULL if there is not
// enough memory.
struct process *process_create(const char *name);

// Adds empty memory. The address and the size must be multiples of the page size.
// Returns false if they are not, if something else is already there or if there is
// not enough memory. In the last case, a part can already have been added.
bool process_add_memory(struct process *process, uint64_t address, uint64_t size,
                        enum memory_rights rights);

// Copies data from the kernel into memory of the process, whatever the rights of
// the process itself are. Returns false if a part of it does not exist.
bool process_fill(struct process *process, uint64_t address, const void *data,
                  size_t size);

// Copies data from the process to the kernel. Returns false if the process has no
// access to a part of it.
bool process_read(struct process *process, uint64_t address, void *data, size_t size);

// Starts a thread in the process. The process is freed when its last thread ends.
// Returns false if the process has no memory at the address, or if there is not
// enough memory for the thread.
bool process_start(struct process *process, uint64_t address, uint64_t stack);

// Frees a process that was never started.
void process_discard(struct process *process);

// The process of the current thread, or NULL for a thread of the kernel.
struct process *process_current(void);

// Called when a thread of the process has ended.
void process_thread_ended(struct process *process);

// The address space of a process. For NULL, it is the one of the kernel.
uint64_t process_space(const struct process *process);

#endif
