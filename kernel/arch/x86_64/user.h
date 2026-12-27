// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// The way into unprivileged mode, in which programs run, and back through system
// calls. Interrupts and exceptions also lead back, see interrupt.c.

#ifndef LARIX_X86_64_USER_H
#define LARIX_X86_64_USER_H

// Prepares this CPU core for system calls. Needs gdt_load().
void user_init(void);

#endif
