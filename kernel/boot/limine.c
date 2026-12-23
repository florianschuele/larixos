// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// The only file in the kernel that knows the Limine boot protocol.

#include <stdint.h>

// Tells Limine which revision of its protocol the kernel expects. Limine
// searches the loaded kernel for the first two numbers and sets the third to 0
// if it supports that revision. Without this tag it assumes revision 0, which
// is deprecated and leaves more of the CPU state undefined.
//
// No C code reads the tag yet, so "used" stops the compiler from removing it.
__attribute__((used, aligned(8)))
static volatile uint64_t base_revision[3] = {
    0xf9562b2d5c95a6c8, 0x6a7b384944536bdc, 6,
};
