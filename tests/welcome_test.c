// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// Draws the welcome screen into normal memory. With a file name as argument, it
// also saves the picture in the PPM format.

#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

#include "boot.h"
#include "font.h"
#include "screen.h"
#include "welcome.h"

static uint32_t *draw(size_t width, size_t height)
{
    // Exactly the memory of the screen, so that AddressSanitizer finds every
    // access outside of it.
    uint32_t *pixels = malloc(width * height * sizeof(*pixels));
    if (pixels == NULL) {
        abort();
    }
    struct screen screen = {
        .pixels = pixels, .width = width, .height = height, .stride = width,
        .red_shift = 16, .green_shift = 8, .blue_shift = 0,
    };
    screen_init(&screen);
    welcome_show(&screen);
    return pixels;
}

static size_t count(const uint32_t *pixels, size_t length, uint32_t color)
{
    size_t found = 0;
    for (size_t i = 0; i < length; i++) {
        found += pixels[i] == color;
    }
    return found;
}

static int save(const char *name, const uint32_t *pixels, size_t width, size_t height)
{
    FILE *file = fopen(name, "wb");
    if (file == NULL) {
        return 1;
    }
    fprintf(file, "P6 %zu %zu 255\n", width, height);
    for (size_t i = 0; i < width * height; i++) {
        fputc((int)(pixels[i] >> 16 & 255), file);
        fputc((int)(pixels[i] >> 8 & 255), file);
        fputc((int)(pixels[i] & 255), file);
    }
    return fclose(file);
}

int main(int argc, char **argv)
{
    enum { WIDTH = 1280, HEIGHT = 800, HEADER = 160 };
    int failures = 0;

    uint32_t *pixels = draw(WIDTH, HEIGHT);
    if (argc > 1) {
        return save(argv[1], pixels, WIDTH, HEIGHT);
    }

    // Every font pixel is a block of 7 x 7 white pixels.
    size_t expected = 0;
    for (const char *c = "LarixOS"; *c != '\0'; c++) {
        for (int y = 0; y < FONT_HEIGHT; y++) {
            for (unsigned bits = font_glyphs[*c - FONT_FIRST][y]; bits != 0; bits >>= 1) {
                expected += (bits & 1) * 49;
            }
        }
    }
    if (count(pixels, WIDTH * HEADER, 0xffffff) != expected) {
        printf("welcome test: wrong: large text\n");
        failures++;
    }
    if (count(pixels, WIDTH * HEADER, 0xa9cf8e) < 1000 ||
        count(pixels, WIDTH * HEADER, 0xf2b53a) < 50) {
        printf("welcome test: wrong: logo\n");
        failures++;
    }
    size_t below = (size_t)WIDTH * (HEIGHT - HEADER);
    if (count(pixels + WIDTH * HEADER, below, 0) != below) {
        printf("welcome test: wrong: the text area is not empty\n");
        failures++;
    }
    free(pixels);

    // Too small in one direction: nothing appears.
    static const size_t sizes[][2] = {{600, 800}, {1280, 400}, {8, 16}, {4, 4}};
    for (size_t i = 0; i < sizeof(sizes) / sizeof(sizes[0]); i++) {
        size_t length = sizes[i][0] * sizes[i][1];
        pixels = draw(sizes[i][0], sizes[i][1]);
        if (sizes[i][0] >= FONT_WIDTH && count(pixels, length, 0) != length) {
            printf("welcome test: wrong: small screen %zu\n", i);
            failures++;
        }
        free(pixels);
    }

    if (failures == 0) {
        printf("welcome test: passed\n");
    }
    return failures == 0 ? 0 : 1;
}
