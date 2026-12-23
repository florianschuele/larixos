// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// Counts slowly, to show that it keeps running whatever other programs do.

#include "larix.h"

int main(const void *argument)
{
    (void)argument;
    static char line[] = "count: 0\n";
    for (int i = 0; i < 5; i++) {
        line[sizeof("count: ") - 1]++;
        PRINT(line);
        sleep(20 * MILLISECOND);
    }
    return 0;
}
