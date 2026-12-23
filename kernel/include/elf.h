// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

#ifndef LARIX_ELF_H
#define LARIX_ELF_H

#include <stddef.h>
#include <stdint.h>

#include "process.h"

// Loads a program in the ELF format into an empty process and sets the address at
// which it starts. The file can contain anything: a wrong one only leads to an
// error. Returns NULL, or the reason if it fails.
const char *elf_load(struct process *process, const void *file, size_t size,
                     uint64_t *start);

#endif
