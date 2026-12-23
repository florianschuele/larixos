// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

#ifndef LARIX_PROGRAM_H
#define LARIX_PROGRAM_H

#include "boot.h"
#include "process.h"

// Starts the first file that the boot loader has loaded as a program, and gives it
// all the others. Returns the process with a reference for the caller, or NULL if
// there is no file or an error, which is printed.
struct process *program_start_first(const struct boot_info *info);

#endif
