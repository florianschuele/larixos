// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

#include "screen.h"

#include <stddef.h>
#include <stdint.h>

#include "boot.h"
#include "font.h"

// Enough for 3840x2160 pixels. A larger screen is used only in part.
enum {
    MAX_COLUMNS = 3840 / FONT_WIDTH,
    MAX_ROWS = 2160 / FONT_HEIGHT,
};

static struct screen screen;
static size_t columns; // 0 if there is no screen.
static size_t rows;
static size_t top; // First line of pixels of the text area.
static size_t column;
static size_t row;

// What the screen shows. Reading the pixels back would be very slow, so
// scrolling works on this copy.
static char text[MAX_ROWS][MAX_COLUMNS];

static size_t smaller(size_t a, size_t b)
{
    return a < b ? a : b;
}

static uint32_t color(unsigned red, unsigned green, unsigned blue)
{
    return red << screen.red_shift | green << screen.green_shift |
           blue << screen.blue_shift;
}

static void draw(size_t left, size_t upper, char c)
{
    if (c < FONT_FIRST || c >= FONT_FIRST + FONT_COUNT) {
        c = '?';
    }
    const uint8_t *glyph = font_glyphs[c - FONT_FIRST];

    uint32_t white = color(255, 255, 255);

    volatile uint32_t *line = screen.pixels + upper * screen.stride + left;
    for (size_t y = 0; y < FONT_HEIGHT; y++) {
        for (size_t x = 0; x < FONT_WIDTH; x++) {
            line[x] = (glyph[y] & (0x80U >> x)) != 0 ? white : 0;
        }
        line += screen.stride;
    }
}

static void set(size_t r, size_t c, char new)
{
    if (text[r][c] != new) {
        text[r][c] = new;
        draw(c * FONT_WIDTH, top + r * FONT_HEIGHT, new);
    }
}

static void scroll(void)
{
    for (size_t r = 0; r < rows; r++) {
        for (size_t c = 0; c < columns; c++) {
            char below = ' ';
            if (r + 1 < rows) {
                below = text[r + 1][c];
            }
            set(r, c, below);
        }
    }
}

static void new_line(void)
{
    column = 0;
    if (row + 1 < rows) {
        row++;
    } else {
        scroll();
    }
}

void screen_init(const struct screen *new_screen)
{
    screen = *new_screen;
    columns = smaller(screen.width / FONT_WIDTH, MAX_COLUMNS);
    rows = smaller(screen.height / FONT_HEIGHT, MAX_ROWS);
    top = 0;
    column = 0;
    row = 0;
    if (screen.pixels == NULL || rows == 0) {
        columns = 0;
        return;
    }

    for (size_t y = 0; y < screen.height; y++) {
        for (size_t x = 0; x < screen.width; x++) {
            screen.pixels[y * screen.stride + x] = 0;
        }
    }
    for (size_t r = 0; r < rows; r++) {
        for (size_t c = 0; c < columns; c++) {
            text[r][c] = ' ';
        }
    }
}

void screen_reserve_top(size_t height)
{
    if (columns == 0 || height + FONT_HEIGHT > screen.height) {
        return;
    }
    top = height;
    rows = smaller((screen.height - top) / FONT_HEIGHT, MAX_ROWS);
}

void screen_set_pixel(size_t x, size_t y, unsigned red, unsigned green, unsigned blue)
{
    if (columns != 0 && x < screen.width && y < screen.height) {
        screen.pixels[y * screen.stride + x] = color(red, green, blue);
    }
}

void screen_draw_char(size_t x, size_t y, char c)
{
    if (columns != 0 && x + FONT_WIDTH <= screen.width &&
        y + FONT_HEIGHT <= screen.height) {
        draw(x, y, c);
    }
}

void screen_put(char c)
{
    if (columns == 0) {
        return;
    }
    if (c == '\n') {
        new_line();
        return;
    }
    if (c == '\b') {
        if (column > 0) {
            column--;
        } else if (row > 0) {
            row--;
            column = columns - 1;
        }
        return;
    }
    if (column == columns) {
        new_line();
    }
    set(row, column, c);
    column++;
}
