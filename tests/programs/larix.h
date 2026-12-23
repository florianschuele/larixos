// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// The calls of the kernel for test programs in C.

#ifndef LARIX_TEST_PROGRAM_H
#define LARIX_TEST_PROGRAM_H

#include <stddef.h>
#include <stdint.h>

#include "syscall.h"

// The argument is the one from SYSCALL_PROCESS_START.
int main(const void *argument);

static inline int64_t call(uint64_t number, uint64_t a, uint64_t b, uint64_t c, uint64_t d)
{
    int64_t result;
    register uint64_t fourth __asm__("r10") = d;
    __asm__ volatile("syscall" : "=a"(result)
                     : "a"(number), "D"(a), "S"(b), "d"(c), "r"(fourth)
                     : "rcx", "r11", "memory");
    return result;
}

static inline size_t text_length(const char *text)
{
    size_t length = 0;
    while (text[length] != '\0') {
        length++;
    }
    return length;
}

static inline void print(const char *text)
{
    call(SYSCALL_PRINT, (uintptr_t)text, text_length(text), 0, 0);
}

static inline void sleep(uint64_t milliseconds)
{
    call(SYSCALL_SLEEP, milliseconds, 0, 0, 0);
}

static inline int64_t close(uint64_t handle)
{
    return call(SYSCALL_CLOSE, handle, 0, 0, 0);
}

static inline int64_t create_memory(uint64_t size)
{
    return call(SYSCALL_MEMORY_CREATE, size, 0, 0, 0);
}

static inline int64_t map(uint64_t process, uint64_t memory, uint64_t address, uint64_t rights)
{
    return call(SYSCALL_MEMORY_MAP, process, memory, address, rights);
}

static inline int64_t unmap(uint64_t process, uint64_t address)
{
    return call(SYSCALL_MEMORY_UNMAP, process, address, 0, 0);
}

static inline int64_t create_process(const char *name)
{
    return call(SYSCALL_PROCESS_CREATE, (uintptr_t)name, text_length(name), 0, 0);
}

static inline int64_t give(uint64_t process, uint64_t handle, uint64_t rights)
{
    return call(SYSCALL_PROCESS_GIVE, process, handle, rights, 0);
}

static inline int64_t start_process(uint64_t process, uint64_t address, uint64_t stack,
                                    uint64_t argument)
{
    return call(SYSCALL_PROCESS_START, process, address, stack, argument);
}

static inline int64_t wait(uint64_t process)
{
    return call(SYSCALL_PROCESS_WAIT, process, 0, 0, 0);
}

#endif
