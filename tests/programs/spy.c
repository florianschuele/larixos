// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// Tries to read the memory of the kernel.

#include "larix.h"

int main(const void *argument)
{
    (void)argument;
    print("spy: reading the memory of the kernel\n");
    int stolen = *(volatile int *)0xffffffff80000000;
    print(stolen != 0 ? "NOT STOPPED\n" : "NOT STOPPED, but it is 0\n");
    return 0;
}
