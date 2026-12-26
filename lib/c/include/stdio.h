/* Copyright 2026 Florian Schuele */
/* SPDX-License-Identifier: Apache-2.0 */

/* The simplest output. There is no printf yet. */

#ifndef LARIX_STDIO_H
#define LARIX_STDIO_H

/* Writes a text and the end of a line to the output. */
int puts(const char *line);

/* Writes one character to the output. */
int putchar(int character);

#endif
