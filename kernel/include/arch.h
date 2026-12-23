// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// The functions that every CPU-specific part of the kernel provides. Common
// kernel code reaches the CPU only through this file.

#ifndef LARIX_ARCH_H
#define LARIX_ARCH_H

// Stops this CPU for good.
_Noreturn void arch_halt(void);

#endif
