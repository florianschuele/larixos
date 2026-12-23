// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// Model-specific registers (MSRs): numbered registers for settings of the CPU.

#ifndef LARIX_X86_64_MSR_H
#define LARIX_X86_64_MSR_H

#include <stdint.h>

static inline uint64_t read_msr(uint32_t number)
{
    uint32_t low;
    uint32_t high;
    __asm__ volatile("rdmsr" : "=a"(low), "=d"(high) : "c"(number));
    return (uint64_t)high << 32 | low;
}

static inline void write_msr(uint32_t number, uint64_t value)
{
    __asm__ volatile("wrmsr" : : "a"((uint32_t)value), "d"((uint32_t)(value >> 32)),
                     "c"(number));
}

#endif
