// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// The calls of the kernel for test programs in C.

#ifndef LARIX_TEST_PROGRAM_H
#define LARIX_TEST_PROGRAM_H

#include <stddef.h>
#include <stdint.h>

#include "syscall.h"

int main(void);

static inline int64_t call(uint64_t number, uint64_t a, uint64_t b)
{
    int64_t result;
    __asm__ volatile("syscall" : "=a"(result) : "a"(number), "D"(a), "S"(b)
                     : "rcx", "r11", "memory");
    return result;
}

static inline void print(const char *text)
{
    size_t length = 0;
    while (text[length] != '\0') {
        length++;
    }
    call(SYSCALL_PRINT, (uintptr_t)text, length);
}

static inline void sleep(uint64_t milliseconds)
{
    call(SYSCALL_SLEEP, milliseconds, 0);
}

#endif
