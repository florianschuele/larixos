// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

#ifndef LARIX_X86_64_KEYBOARD_H
#define LARIX_X86_64_KEYBOARD_H

// Turns on the keyboard and its interrupt. Needs the interrupt controllers.
void keyboard_init(void);

// Called for each interrupt of the keyboard.
void keyboard_interrupt(void);

#endif
