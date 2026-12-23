// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// Tries to read the memory of the kernel.

#include "larix.h"

int main(const void *argument)
{
    (void)argument;
    PRINT("spy: reading the memory of the kernel\n");
    int stolen = *(volatile int *)0xffffffff80000000;
    PRINT(stolen != 0 ? "NOT STOPPED\n" : "NOT STOPPED, but it is 0\n");
    return 0;
}
