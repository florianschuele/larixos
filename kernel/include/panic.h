// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

#ifndef LARIX_PANIC_H
#define LARIX_PANIC_H

// Prints the reason and stops the system. For problems that the kernel notices
// itself and cannot solve.
_Noreturn void panic(const char *reason);

#endif
