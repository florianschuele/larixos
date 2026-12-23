// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

#ifndef LARIX_PROGRAM_H
#define LARIX_PROGRAM_H

#include "boot.h"

// Starts a program that the boot loader has loaded. Prints a message if this is
// not possible.
void program_start(const struct boot_file *file);

#endif
