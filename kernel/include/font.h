// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// The font for text on the screen: printable ASCII, one byte per line of a
// character, the leftmost pixel in the highest bit. The build generates the
// data from third_party/spleen/.

#ifndef LARIX_FONT_H
#define LARIX_FONT_H

#include <stdint.h>

enum {
    FONT_WIDTH = 8,
    FONT_HEIGHT = 16,
    FONT_FIRST = ' ',
    FONT_COUNT = 95,
};

extern const uint8_t font_glyphs[FONT_COUNT][FONT_HEIGHT];

#endif
