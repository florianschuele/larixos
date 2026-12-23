// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// Loads correct and damaged files into an imitation of a process.

#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "arch.h"
#include "elf.h"
#include "pages.h"
#include "process.h"

enum { PAGES = 16, BASE = 0x400000 };

static int failures;

// The process: a few pages from BASE on, and their rights.
static uint8_t memory[PAGES * PAGE_SIZE];
static int rights_of[PAGES];

static void check(bool ok, const char *what)
{
    if (!ok) {
        printf("elf test: wrong: %s\n", what);
        failures++;
    }
}

bool process_add_memory(struct process *process, uint64_t address, uint64_t size,
                        enum memory_rights rights)
{
    (void)process;
    if (address % PAGE_SIZE != 0 || size % PAGE_SIZE != 0 || size == 0 ||
        address + size < address || address + size > ARCH_USER_END) {
        printf("elf test: wrong: impossible memory requested\n");
        abort();
    }
    if (address < BASE || address + size > BASE + sizeof(memory)) {
        return false;
    }
    for (uint64_t i = (address - BASE) / PAGE_SIZE; i < (address + size - BASE) / PAGE_SIZE; i++) {
        if (rights_of[i] != -1) {
            return false;
        }
        rights_of[i] = (int)rights;
    }
    return true;
}

bool process_fill(struct process *process, uint64_t address, const void *data, size_t size)
{
    (void)process;
    if (address < BASE || address - BASE > sizeof(memory) ||
        size > sizeof(memory) - (address - BASE)) {
        return false;
    }
    memcpy(memory + (address - BASE), data, size);
    return true;
}

static void put(uint8_t *at, uint64_t value, size_t size)
{
    for (size_t i = 0; i < size; i++) {
        at[i] = (uint8_t)(value >> 8 * i);
    }
}

enum { HEADER = 64, SEGMENT = 56, SEGMENTS = 3, FILE_SIZE = HEADER + SEGMENTS * SEGMENT + 300 };

static void put_segment(uint8_t *file, int number, uint32_t type, uint32_t flags,
                        uint64_t offset, uint64_t address, uint64_t in_file,
                        uint64_t in_memory)
{
    uint8_t *s = file + HEADER + number * SEGMENT;
    put(s, type, 4);
    put(s + 4, flags, 4);
    put(s + 8, offset, 8);
    put(s + 16, address, 8);
    put(s + 32, in_file, 8);
    put(s + 40, in_memory, 8);
}

// Code at 400000, constants at 401010 and data at 402100 that needs three pages.
static void build(uint8_t *file)
{
    static const uint8_t start[] = {0x7f, 'E', 'L', 'F', 2, 1, 1};
    memset(file, 0, FILE_SIZE);
    memcpy(file, start, sizeof(start));
    put(file + 16, 2, 2);
    put(file + 18, 62, 2);
    put(file + 24, BASE + 8, 8);
    put(file + 32, HEADER, 8);
    put(file + 54, SEGMENT, 2);
    put(file + 56, SEGMENTS, 2);
    size_t data = HEADER + SEGMENTS * SEGMENT;
    put_segment(file, 0, 1, 5, data, BASE, 100, 100);
    put_segment(file, 1, 1, 4, data + 100, BASE + 0x1010, 100, 100);
    put_segment(file, 2, 1, 6, data + 200, BASE + 0x2100, 100, 0x2000);
    for (size_t i = 0; i < 300; i++) {
        file[data + i] = (uint8_t)(i + 1);
    }
}

static const char *load(const uint8_t *file, size_t size, uint64_t *start)
{
    memset(memory, 0, sizeof(memory));
    for (size_t i = 0; i < PAGES; i++) {
        rights_of[i] = -1;
    }
    return elf_load(NULL, file, size, start);
}

static bool refused(const uint8_t *file, size_t size, const char *part_of_reason)
{
    uint64_t start;
    const char *reason = load(file, size, &start);
    return reason != NULL && strstr(reason, part_of_reason) != NULL;
}

int main(void)
{
    // Exactly the size of the file, so that AddressSanitizer finds every access
    // behind its end.
    uint8_t *file = malloc(FILE_SIZE);
    if (file == NULL) {
        abort();
    }
    uint64_t start = 0;
    build(file);
    check(load(file, FILE_SIZE, &start) == NULL && start == BASE + 8, "correct file");
    check(memory[0] == 1 && memory[99] == 100 && memory[100] == 0, "code");
    check(memory[0x1010] == 101 && memory[0x2100] == 201 && memory[0x2163] == 44,
          "constants and data");
    check(rights_of[0] == MEMORY_EXECUTE && rights_of[1] == MEMORY_READ &&
              rights_of[2] == MEMORY_WRITE && rights_of[4] == MEMORY_WRITE &&
              rights_of[5] == -1, "access rights");

    for (size_t size = 0; size < FILE_SIZE; size++) {
        uint8_t *part = malloc(size == 0 ? 1 : size);
        if (part == NULL) {
            abort();
        }
        memcpy(part, file, size);
        if (load(part, size, &start) == NULL) {
            check(false, "incomplete file");
        }
        free(part);
    }

    uint8_t *s = file + HEADER;
    put(s + 4, 7, 4);
    check(refused(file, FILE_SIZE, "both writable and executable"), "all rights at once");
    build(file);
    put(s, 3, 4);
    check(refused(file, FILE_SIZE, "shared libraries"), "shared libraries");
    build(file);
    put(s + 8, UINT64_MAX - 50, 8);
    check(refused(file, FILE_SIZE, "incomplete"), "offset with overflow");
    build(file);
    put(s + 16, UINT64_MAX - 50, 8);
    check(refused(file, FILE_SIZE, "impossible"), "address with overflow");
    build(file);
    put(s + 16, 0xffffffff80000000, 8);
    check(refused(file, FILE_SIZE, "impossible"), "address of the kernel");
    build(file);
    put(s + 40, 99, 8);
    check(refused(file, FILE_SIZE, "impossible"), "more in the file than in memory");
    build(file);
    put(s + 40, UINT64_MAX, 8);
    check(refused(file, FILE_SIZE, "impossible"), "enormous size");
    build(file);
    put(s + SEGMENT + 16, BASE + 0x200, 8);
    check(refused(file, FILE_SIZE, "not available"), "two parts in the same page");
    build(file);
    put(file + 18, 183, 2);
    check(refused(file, FILE_SIZE, "not a program"), "program for another CPU");

    // Random damage must never lead to an access outside of the file.
    srand(1);
    for (int i = 0; i < 300000; i++) {
        build(file);
        for (int n = rand() % 4 + 1; n > 0; n--) {
            size_t at = (size_t)rand() % (HEADER + SEGMENTS * SEGMENT);
            static const uint8_t special[] = {0, 1, 0x7f, 0x80, 0xff};
            file[at] = rand() % 2 == 0 ? (uint8_t)rand() : special[rand() % 5];
        }
        load(file, FILE_SIZE, &start);
    }
    free(file);

    if (failures == 0) {
        printf("elf test: passed\n");
    }
    return failures == 0 ? 0 : 1;
}
