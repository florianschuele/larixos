// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

#include "welcome.h"

#include <stddef.h>
#include <stdint.h>

#include "boot.h"
#include "font.h"
#include "logo.h"
#include "screen.h"

enum {
    SCALE = 8, // Size of one font pixel in the large text.
    MARGIN = 16,
    GAP = 32, // Between the logo and the text.
    HEADER_HEIGHT = LOGO_SIZE + 2 * MARGIN,
};

static const char title[] = "LarixOS";
enum {
    TITLE_LENGTH = sizeof(title) - 1,
    TITLE_WIDTH = TITLE_LENGTH * FONT_WIDTH * SCALE,
    HEADER_WIDTH = LOGO_SIZE + GAP + TITLE_WIDTH,
};

static size_t uptime_right; // Where the uptime ends, or 0 if it is not shown.

static void draw_logo(size_t left, size_t top)
{
    for (size_t y = 0; y < LOGO_SIZE; y++) {
        for (size_t x = 0; x < LOGO_SIZE; x++) {
            unsigned pair = logo_pixels[y][x / 2];
            unsigned pixel = x % 2 == 0 ? pair >> 4 : pair & 0xf;
            const uint8_t *color = logo_colors[pixel >> 3];
            unsigned level = pixel & 7;
            screen_set_pixel(left + x, top + y,
                             color[0] * level / LOGO_BRIGHTEST,
                             color[1] * level / LOGO_BRIGHTEST,
                             color[2] * level / LOGO_BRIGHTEST);
        }
    }
}

// Draws every pixel of the font as a block. The blocks are one pixel smaller
// than their distance, which leaves a fine grid between them.
static void draw_large(char c, size_t left, size_t top)
{
    const uint8_t *glyph = font_glyphs[c - FONT_FIRST];
    for (size_t y = 0; y < (size_t)FONT_HEIGHT * SCALE; y++) {
        for (size_t x = 0; x < (size_t)FONT_WIDTH * SCALE; x++) {
            int set = (glyph[y / SCALE] & (0x80U >> (x / SCALE))) != 0;
            int grid = x % SCALE == SCALE - 1 || y % SCALE == SCALE - 1;
            if (set && !grid) {
                screen_set_pixel(left + x, top + y, 255, 255, 255);
            }
        }
    }
}

void welcome_show(const struct screen *screen)
{
    uptime_right = 0;
    // At least two thirds of the screen stay free for text.
    if (screen->pixels == NULL || screen->width < HEADER_WIDTH ||
        screen->height < (size_t)3 * HEADER_HEIGHT) {
        return;
    }

    size_t left = (screen->width - HEADER_WIDTH) / 2;
    draw_logo(left, MARGIN);
    // One block lower, because the letters have more space below than above.
    for (size_t i = 0; i < TITLE_LENGTH; i++) {
        size_t x = left + LOGO_SIZE + GAP + i * FONT_WIDTH * SCALE;
        draw_large(title[i], x, MARGIN + SCALE);
    }
    screen_reserve_top(HEADER_HEIGHT);
    uptime_right = screen->width - MARGIN;
}

void welcome_show_uptime(uint64_t seconds)
{
    if (uptime_right == 0) {
        return;
    }

    // From right to left, for example "Uptime 1:02:03". The hours have as many
    // digits as they need.
    enum { FIXED_DIGITS = 5 };
    size_t x = uptime_right;
    uint64_t rest = seconds;
    for (int i = 0; i < FIXED_DIGITS || rest != 0; i++) {
        if (i == 2 || i == 4) {
            x -= FONT_WIDTH;
            screen_draw_char(x, MARGIN, ':');
        }
        // The tens of seconds and minutes only go up to 5.
        unsigned base = i == 1 || i == 3 ? 6 : 10;
        x -= FONT_WIDTH;
        screen_draw_char(x, MARGIN, (char)('0' + rest % base));
        rest /= base;
    }

    static const char label[] = "Uptime ";
    for (size_t i = sizeof(label) - 1; i > 0; i--) {
        x -= FONT_WIDTH;
        screen_draw_char(x, MARGIN, label[i - 1]);
    }
}
