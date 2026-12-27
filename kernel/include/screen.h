// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

#ifndef LARIX_SCREEN_H
#define LARIX_SCREEN_H

#include <stddef.h>

#include "boot.h"

// Text on the screen, for early messages and crash reports. Without a screen,
// these functions do nothing.
void screen_init(const struct screen *screen);

// Prints one character. '\n' starts a new line. '\b' goes back by one character,
// if needed to the end of the line above, and erases nothing.
//
// A few sequences of characters move the position or erase text, as terminals know
// them. Each one starts with the character 27 and "[":
//   H       to the upper left corner, or with "ROW;COLUMN" in front to that place,
//           both counted from 1
//   2J      erases everything
//   K       erases from the position to the end of the line
// Every other sequence of this form is left out.
void screen_put(char c);

// Gives the screen to a program. From then on, the functions here draw nothing: a
// driver outside of the kernel owns the screen. Returns the screen, or NULL if
// there is none.
const struct screen *screen_lend(void);

// Takes the screen back, empty, for the report about a crash. Nothing else brings
// the kernel to draw again.
void screen_take_back(void);

// Keeps text out of the top of the screen. Call it before the first text.
void screen_reserve_top(size_t height);

// Sets one pixel. Each colour goes from 0 to 255.
void screen_set_pixel(size_t x, size_t y, unsigned red, unsigned green, unsigned blue);

// Draws one character at any position, given in pixels. Meant for the reserved
// area: text elsewhere does not scroll and can be overwritten.
void screen_draw_char(size_t x, size_t y, char c);

#endif
