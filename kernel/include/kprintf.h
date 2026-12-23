// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

#ifndef LARIX_KPRINTF_H
#define LARIX_KPRINTF_H

// Prints a message on the serial port and the screen. Works like printf, with these parts:
//
//   conversions   %d %i %u %x %c %s %p %%
//   sizes         l, ll and z for %d %i %u %x
//   width         %8u pads with spaces, %08x with zeros
//
// %p always prints all 16 digits. Anything else is printed unchanged. The
// attribute lets the compiler check the arguments against the format.
__attribute__((format(printf, 1, 2)))
void kprintf(const char *format, ...);

#endif
