// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

#ifndef LARIX_SYSCALL_RUN_H
#define LARIX_SYSCALL_RUN_H

#include <stdint.h>

// Runs a system call of the current process and returns its result.
int64_t syscall_run(uint64_t number, const uint64_t arguments[4]);

#endif
