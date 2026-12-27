// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// A process is an address space with a thread that runs in it, without access to
// the kernel or to other processes. All functions need the kernel lock. Those that
// return a number return 0 or an error from syscall.h.

#ifndef LARIX_PROCESS_H
#define LARIX_PROCESS_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#include "syscall.h"

struct channel;
struct handle;
struct handle_table;
struct memory;
struct process;

// Creates an empty process with one reference. The name is copied, and cut off if it
// is too long. Returns NULL if there is not enough memory.
struct process *process_create(const char *name, size_t length);

// Makes memory accessible at an address and keeps a reference until it is unmapped.
int64_t process_map(struct process *process, struct memory *memory, uint64_t address,
                    enum memory_rights rights);
int64_t process_unmap(struct process *process, uint64_t address);

// Creates memory and maps it. The address and the size must be multiples of the page
// size. Returns false if this is not possible.
bool process_add_memory(struct process *process, uint64_t address, uint64_t size,
                        enum memory_rights rights);

// Copies data from the kernel into memory of the process, whatever the rights of
// the process itself are. Returns false if a part of it does not exist.
bool process_fill(struct process *process, uint64_t address, const void *data,
                  size_t size);

// Copies data from the process to the kernel. Returns false if the process has no
// access to a part of it.
bool process_read(struct process *process, uint64_t address, void *data, size_t size);

// The opposite direction. Returns false, without having copied everything, if the
// process may not write to a part of it.
bool process_write(struct process *process, uint64_t address, const void *data,
                   size_t size);
bool process_can_write(struct process *process, uint64_t address, size_t size);

// Adds a handle to the table of the process. Returns its number or an error.
int64_t process_give(struct process *process, const struct handle *handle);

// Sets the priority of a process that has not started. It cannot be higher than the
// one of the current process, unless the kernel itself calls this.
int64_t process_set_priority(struct process *process, uint64_t priority);

// Starts the process, which is possible only once. It finds the argument in rdi.
int64_t process_start(struct process *process, uint64_t address, uint64_t stack,
                      uint64_t argument);

// Waits until the process has ended. Returns its result or an error.
int64_t process_wait(struct process *process);

// Ends the current process.
_Noreturn void process_exit(int64_t result);

// Ends another process, or the current one. It never runs as a program again, but
// its thread first has to give up whatever it is doing in the kernel. Until then,
// the process still exists.
int64_t process_end(struct process *process);

// Sends a notification with these bits into the channel when the process ends, or at
// once if it has. Replaces an earlier request for this process, so the end of a
// process takes the same time however many want to know about it.
int64_t process_watch(struct process *process, struct channel *channel, uint64_t bits);

// The last step before the current thread runs as a program, for the first time or
// again. Lets more urgent threads run first, and does not return if something has
// ended the process. Does nothing for threads of the kernel.
void process_before_running(void);

// The process of the current thread, or NULL for a thread of the kernel.
struct process *process_current(void);

struct handle_table *process_handles(struct process *process);

// The address space of a process. For NULL, it is the one of the kernel.
uint64_t process_space(const struct process *process);

// Called when the thread of the process no longer runs.
void process_thread_ended(struct process *process);

// Called when nothing refers to the process any more.
void process_destroy(struct process *process);

// Adds to the time for which the process has used the CPU, in the unit of
// arch_cycles().
void process_add_time(struct process *process, uint64_t cycles);

// Fills in what is known about the running process with the lowest number that is
// higher than the given one. Returns false if there is none. This goes through the
// list of all processes.
struct process_info;
bool process_info_after(uint64_t number, struct process_info *info);

// Ends the process with a number. Returns an error from syscall.h if there is none.
int64_t process_end_number(uint64_t number);

#endif
