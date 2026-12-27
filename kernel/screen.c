// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

#include "screen.h"

#include <stdbool.h>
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
static bool lent; // A program owns the screen, see screen_lend().

// A sequence that moves the position or erases text, see screen.h. While one
// arrives, its numbers are collected here.
enum { ESCAPE = 27, MOST_NUMBERS = 2 };
static enum { TEXT, AFTER_ESCAPE, IN_SEQUENCE } state;
static size_t numbers[MOST_NUMBERS];
static size_t number_count;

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

const struct screen *screen_lend(void)
{
    if (screen.pixels == NULL) {
        return NULL;
    }
    lent = true;
    return &screen;
}

void screen_take_back(void)
{
    if (lent) {
        lent = false;
        screen_init(&screen);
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
    if (lent) {
        return;
    }
    if (columns != 0 && x < screen.width && y < screen.height) {
        screen.pixels[y * screen.stride + x] = color(red, green, blue);
    }
}

void screen_draw_char(size_t x, size_t y, char c)
{
    if (lent) {
        return;
    }
    if (columns != 0 && x + FONT_WIDTH <= screen.width &&
        y + FONT_HEIGHT <= screen.height) {
        draw(x, y, c);
    }
}

// Carries out a sequence, whose last character says what it does.
static void finish_sequence(char last)
{
    if (last == 'H') {
        size_t wanted_row = number_count >= 1 && numbers[0] > 0 ? numbers[0] - 1 : 0;
        size_t wanted_column = number_count >= 2 && numbers[1] > 0 ? numbers[1] - 1 : 0;
        row = smaller(wanted_row, rows - 1);
        column = smaller(wanted_column, columns - 1);
    } else if (last == 'J' && number_count >= 1 && numbers[0] == 2) {
        for (size_t r = 0; r < rows; r++) {
            for (size_t c = 0; c < columns; c++) {
                set(r, c, ' ');
            }
        }
    } else if (last == 'K') {
        for (size_t c = column; c < columns; c++) {
            set(row, c, ' ');
        }
    }
}

// Takes a character of a sequence. Returns false if the character is normal text.
static bool in_sequence(char c)
{
    if (state == TEXT) {
        if (c != ESCAPE) {
            return false;
        }
        state = AFTER_ESCAPE;
    } else if (state == AFTER_ESCAPE) {
        if (c != ESCAPE) {
            state = c == '[' ? IN_SEQUENCE : TEXT;
        }
        numbers[0] = numbers[1] = 0;
        number_count = 0;
    } else if (c >= '0' && c <= '9') {
        if (number_count == 0) {
            number_count = 1;
        }
        size_t *number = &numbers[number_count - 1];
        *number = smaller(*number * 10 + (size_t)(c - '0'), MAX_COLUMNS);
    } else if (c == ';') {
        number_count = smaller(number_count + 1, MOST_NUMBERS);
        if (number_count == 1) {
            number_count = 2;
        }
    } else if (c < ' ' || c > '?') {
        // The characters from the space to the question mark belong to the inside
        // of a sequence. Every other one ends it.
        state = TEXT;
        finish_sequence(c);
    }
    return true;
}

void screen_put(char c)
{
    if (lent || columns == 0 || in_sequence(c)) {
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
