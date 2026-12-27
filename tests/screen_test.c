// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// Draws text into a block of normal memory and reads it back.

#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "boot.h"
#include "font.h"
#include "screen.h"

enum { WHITE = 0xffffff, UNTOUCHED = 0x123456 };

static struct screen screen;
static int failures;

static void check(int ok, const char *what)
{
    if (!ok) {
        printf("screen test: wrong: %s\n", what);
        failures++;
    }
}

// Allocates exactly the memory of the screen, so that AddressSanitizer finds
// every access outside of it. Each line has a few unused pixels at its end.
static void start(size_t width, size_t height)
{
    free((void *)screen.pixels);
    screen = (struct screen){
        .width = width, .height = height, .stride = width + 5,
        .red_shift = 16, .green_shift = 8, .blue_shift = 0,
    };
    uint32_t *pixels = malloc(height * screen.stride * sizeof(*pixels));
    if (pixels == NULL) {
        abort();
    }
    for (size_t i = 0; i < height * screen.stride; i++) {
        pixels[i] = UNTOUCHED;
    }
    screen.pixels = pixels;
    screen_init(&screen);
}

static void print(const char *s)
{
    while (*s != '\0') {
        screen_put(*s++);
    }
}

// Returns the character at a position, or 0 if the pixels show none.
static char read_back(size_t row, size_t column)
{
    uint8_t seen[FONT_HEIGHT] = {0};
    for (size_t y = 0; y < FONT_HEIGHT; y++) {
        for (size_t x = 0; x < FONT_WIDTH; x++) {
            uint32_t pixel = screen.pixels[(row * FONT_HEIGHT + y) * screen.stride +
                                           column * FONT_WIDTH + x];
            seen[y] = (uint8_t)(seen[y] << 1 | (pixel == WHITE));
        }
    }
    for (int i = 0; i < FONT_COUNT; i++) {
        if (memcmp(seen, font_glyphs[i], sizeof(seen)) == 0) {
            return (char)(FONT_FIRST + i);
        }
    }
    return 0;
}

static int shows(size_t row, const char *expected)
{
    for (size_t i = 0; expected[i] != '\0'; i++) {
        if (read_back(row, i) != expected[i]) {
            return 0;
        }
    }
    return 1;
}

int main(void)
{
    // The shape itself, to notice a font that is mirrored or upside down.
    static const char *const letter[FONT_HEIGHT] = {
        "........", "........", "##......", "##......", "##......", "##......",
        "##......", "##......", "##......", "##......", "##......", ".######.",
        "........", "........", "........", "........",
    };
    start(80, 48);
    print("L");
    int same = 1;
    for (size_t y = 0; y < FONT_HEIGHT; y++) {
        for (size_t x = 0; x < FONT_WIDTH; x++) {
            uint32_t expected = letter[y][x] == '#' ? WHITE : 0;
            same &= screen.pixels[y * screen.stride + x] == expected;
        }
    }
    check(same, "shape of the letter L");

    // 10 columns and 3 rows.
    start(80, 48);
    print("ab\ncd");
    check(shows(0, "ab        ") && shows(1, "cd        "), "new line");

    start(80, 48);
    print("0123456789");
    check(shows(0, "0123456789") && shows(1, "          "), "full line");
    print("x");
    check(shows(1, "x "), "long line continues below");

    start(80, 48);
    print("abc\b \bd");
    check(shows(0, "abd "), "erasing a character");
    print("4567890x\b \b\b \b9");
    check(shows(0, "abd4567899") && shows(1, "  "), "erasing across lines");
    start(80, 48);
    print("\b\bx");
    check(shows(0, "x "), "going back at the very start");

    start(80, 48);
    print("one\ntwo\nthree\nfour");
    check(shows(0, "two  ") && shows(1, "three") && shows(2, "four "), "scrolling");

    start(80, 48);
    print("\x01\xff~");
    check(shows(0, "\?\?~"), "unknown characters");

    // Sequences that move the position and erase text.
    start(80, 48);
    print("one\ntwo\nthree\x1b[2;2Hxy");
    check(shows(0, "one ") && shows(1, "txy ") && shows(2, "three"), "to a place");
    print("\x1b[HO\x1b[3;3H\x1b[K");
    check(shows(0, "One ") && shows(2, "th        "), "erasing the rest of a line");
    print("\x1b[9;99Hz");
    check(shows(2, "th       z"), "a place outside of the screen");
    print("\x1b[2J\x1b[Hnew");
    check(shows(0, "new       ") && shows(1, "          ") && shows(2, "          "),
          "erasing everything");
    print("\x1b[31m!\x1b[?25l\x1b[0J?");
    check(shows(0, "new!?     "), "sequences that are left out");
    print("\x1b\x1b[Hx\x1b");
    check(shows(0, "xew!?     "), "a sequence that starts twice");
    print("[2J");
    check(shows(0, "          "), "a sequence in two pieces");

    // A program owns the screen: nothing is drawn, until the kernel takes it back
    // for a report, on an empty screen.
    start(80, 48);
    print("before");
    check(screen_lend() == &screen || screen_lend() != NULL, "lending the screen");
    print("\nhidden");
    screen_set_pixel(0, 40, 255, 255, 255);
    check(shows(0, "before    ") && shows(1, "          "), "nothing drawn while lent");
    check(screen.pixels[40 * screen.stride] != WHITE, "no pixel while lent");
    screen_take_back();
    print("report");
    check(shows(0, "report    ") && shows(1, "          "), "an empty screen for the report");

    // A header of 20 pixels leaves one row less, and scrolling never touches it.
    start(80, 68);
    screen_reserve_top(20);
    screen_set_pixel(3, 19, 0x12, 0x34, 0x57);
    print("one\ntwo\nthree\nfour");
    check(screen.pixels[19 * screen.stride + 3] == 0x123457, "header stays");
    screen.pixels += 20 * screen.stride;
    check(shows(0, "two  ") && shows(2, "four "), "text below the header");
    screen.pixels -= 20 * screen.stride;

    int clean = 1;
    for (size_t y = 0; y < screen.height; y++) {
        for (size_t x = screen.width; x < screen.stride; x++) {
            clean &= screen.pixels[y * screen.stride + x] == UNTOUCHED;
        }
    }
    check(clean, "pixels outside the visible part");

    // Sizes that do not fit the font, are too small or are too large.
    start(85, 50);
    print("0123456789x\n\n\n\n");
    start(7, 100);
    print("x\n");
    start(100, 15);
    print("x\n");
    start(4100, 2400);
    for (int i = 0; i < 200; i++) {
        print("line\n");
    }
    check(shows(0, "line") && shows(133, "line") && shows(134, "    "), "large screen");

    free((void *)screen.pixels);
    screen = (struct screen){0};
    screen_init(&screen);
    print("no screen\n");

    if (failures == 0) {
        printf("screen test: passed\n");
    }
    return failures == 0 ? 0 : 1;
}
