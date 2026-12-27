// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

#ifndef LARIX_X86_64_PAGING_H
#define LARIX_X86_64_PAGING_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

// Makes one page (4 KiB) of device registers accessible and returns its
// address. The physical address must be the start of a page. Needs
// arch_paging_init().
volatile uint32_t *map_device(uint64_t physical);

// Lets a further CPU core use the tables of the kernel. The first function needs no
// stack and nothing but the tables, so a core can call it as its first step.
uint64_t paging_kernel_space(void);
void paging_init_cpu(void);

// Makes this core forget what it remembers about addresses.
void paging_forget(void);

// Makes connected pages of memory accessible at another address as well.
void map_memory(uint64_t address, uint64_t physical, uint64_t size);

#endif
