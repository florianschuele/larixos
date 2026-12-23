// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

#include "stack.h"

#include <stdint.h>

#include "arch.h"
#include "boot.h"
#include "pages.h"

__attribute__((aligned(PAGE_SIZE))) struct kernel_stack kernel_stack;

_Noreturn void arch_start(const struct boot_info *info)
{
    // The 0 in rbp and the 0 in place of a return address end the stack trace of
    // a crash report.
    __asm__ volatile(
        "movq %0, %%rsp\n"
        "xorl %%ebp, %%ebp\n"
        "pushq $0\n"
        "jmp kernel_main\n"
        :
        : "r"((uintptr_t)kernel_stack.stack + KERNEL_STACK_SIZE), "D"(info));
    __builtin_unreachable();
}
