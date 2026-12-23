// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

#ifndef LARIX_X86_64_PAGING_H
#define LARIX_X86_64_PAGING_H

#include <stdint.h>

#include "boot.h"

// Makes one page (4 KiB) of device registers accessible and returns its
// address. The physical address must be the start of a page.
volatile uint32_t *map_device(const struct boot_info *info, uint64_t physical);

#endif
