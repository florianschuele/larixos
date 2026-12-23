// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

#ifndef LARIX_X86_64_PAGING_H
#define LARIX_X86_64_PAGING_H

#include <stdint.h>

// Makes one page (4 KiB) of device registers accessible and returns its
// address. The physical address must be the start of a page. Needs
// arch_paging_init().
volatile uint32_t *map_device(uint64_t physical);

// Makes connected pages of memory accessible at another address as well.
void map_memory(uint64_t address, uint64_t physical, uint64_t size);

#endif
