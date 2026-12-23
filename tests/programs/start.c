// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

#include "larix.h"

_Noreturn void _start(void);

// The first code of every test program. The stack pointer is a multiple of 16 here,
// as main() expects it for the caller. The argument is already in rdi.
__attribute__((naked)) _Noreturn void _start(void)
{
    __asm__("call main\n"
            "movl %eax, %edi\n"
            "xorl %eax, %eax\n" // SYSCALL_EXIT
            "syscall\n");
}
_Static_assert(SYSCALL_EXIT == 0, "the number above is wrong");
