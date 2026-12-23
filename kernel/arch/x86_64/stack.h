// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

#ifndef LARIX_X86_64_STACK_H
#define LARIX_X86_64_STACK_H

#include <stdbool.h>
#include <stdint.h>

#include "pages.h"

enum { KERNEL_STACK_SIZE = 16 * 1024 };

// A stack grows downwards. The page below it stays unmapped, so that using too
// much leads to a crash report and not to damaged data.
struct kernel_stack {
    uint8_t guard[PAGE_SIZE];
    uint8_t stack[KERNEL_STACK_SIZE];
};

// The stack of the first thread.
extern struct kernel_stack first_stack;

// Whether an address is in the unmapped page below a stack.
bool stack_guard_contains(uint64_t address);

#endif
