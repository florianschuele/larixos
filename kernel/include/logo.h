// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// The logo, drawn by the build from docs/logo-dark.svg. Each byte holds two
// pixels, the left one in the upper half. Of its 4 bits, the highest selects
// the colour and the others give the brightness from 0 to 7.

#ifndef LARIX_LOGO_H
#define LARIX_LOGO_H

#include <stdint.h>

enum {
    LOGO_SIZE = 128,
    LOGO_BRIGHTEST = 7,
};

extern const uint8_t logo_colors[2][3]; // Red, green, blue.
extern const uint8_t logo_pixels[LOGO_SIZE][LOGO_SIZE / 2];

#endif
