// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// Calculates with floating-point numbers. The build creates two programs from this
// file, each with its own SEED. They run at the same time and must not change the
// registers of each other.

#include "larix.h"

enum { ROUNDS = 300 + 100 * SEED };

// Fills all 16 registers, keeps the CPU busy and compares.
static int registers_changed(uint64_t value)
{
    uint64_t wide[2] = {value, ~value};
    uint32_t equal = 0;
    __asm__ volatile(
        ".irp n, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15\n"
        "    movdqu %1, %%xmm\\n\n"
        ".endr\n"
        "movl $2000000, %%ecx\n"
        "1: decl %%ecx\n"
        "jnz 1b\n"
        ".irp n, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15\n"
        "    pcmpeqd %%xmm0, %%xmm\\n\n"
        ".endr\n"
        ".irp n, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15\n"
        "    pand %%xmm\\n, %%xmm1\n"
        ".endr\n"
        "movdqu %1, %%xmm2\n"
        "pcmpeqd %%xmm0, %%xmm2\n"
        "pand %%xmm2, %%xmm1\n"
        "pmovmskb %%xmm1, %0\n"
        : "=r"(equal)
        : "m"(wide)
        : "ecx", "cc", "xmm0", "xmm1", "xmm2", "xmm3", "xmm4", "xmm5", "xmm6", "xmm7",
          "xmm8", "xmm9", "xmm10", "xmm11", "xmm12", "xmm13", "xmm14", "xmm15");
    return equal != 0xffff;
}

// The older unit has its own registers. Adds up 1 + 1/2 + 1/4 and so on.
static int sum_wrong(void)
{
    volatile long double part = SEED;
    long double sum = 0;
    for (int i = 0; i < 40; i++) {
        sum += part;
        part /= 2;
    }
    long double missing = 2 * SEED - sum;
    return missing <= 0 || missing > 0.0001L;
}

int main(const void *argument)
{
    (void)argument;
    int errors = 0;
    for (uint64_t i = 0; i < ROUNDS; i++) {
        errors += registers_changed((i + 1) * SEED * 0x0123456789abcdef);
        errors += sum_wrong();
    }
    print(errors == 0 ? NAME ": all results right\n" : NAME ": WRONG RESULT\n");
    return 0;
}
