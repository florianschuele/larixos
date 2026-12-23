// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

#include "elf.h"

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#include "arch.h"
#include "pages.h"
#include "process.h"
#include "syscall.h"

struct __attribute__((packed)) header {
    uint8_t mark[4];
    uint8_t bits;
    uint8_t byte_order;
    uint8_t unused_1[10];
    uint16_t type;
    uint16_t cpu;
    uint32_t version;
    uint64_t start;
    uint64_t segments; // Where the list of segments is in the file.
    uint64_t unused_2;
    uint32_t flags;
    uint16_t header_size;
    uint16_t segment_size;
    uint16_t segment_count;
    uint16_t unused_3[3];
};
_Static_assert(sizeof(struct header) == 64, "wrong size of the ELF header");

// A part of the program that has the same access rights everywhere.
struct __attribute__((packed)) segment {
    uint32_t type;
    uint32_t flags;
    uint64_t offset; // In the file.
    uint64_t address;
    uint64_t unused;
    uint64_t file_size;
    uint64_t memory_size; // The rest behind the data from the file is 0.
    uint64_t alignment;
};
_Static_assert(sizeof(struct segment) == 56, "wrong size of an ELF segment");

enum {
    BITS_64 = 2,
    LITTLE_ENDIAN = 1,
    PROGRAM = 2, // With fixed addresses.
};

enum {
    SEGMENT_LOAD = 1,
    SEGMENT_INTERPRETER = 3, // Needs a second program that loads libraries.
};

enum {
    FLAG_EXECUTE = 1 << 0,
    FLAG_WRITE = 1 << 1,
};

static bool is_program(const struct header *h)
{
    return h->mark[0] == 0x7f && h->mark[1] == 'E' && h->mark[2] == 'L' &&
           h->mark[3] == 'F' && h->bits == BITS_64 && h->byte_order == LITTLE_ENDIAN &&
           h->type == PROGRAM && h->cpu == ARCH_ELF_CPU;
}

static const char *load_segment(struct process *process, const uint8_t *file,
                                size_t size, const struct segment *s)
{
    if (s->offset > size || s->file_size > size - s->offset) {
        return "the file is incomplete";
    }
    if (s->file_size > s->memory_size || s->memory_size > ARCH_USER_END ||
        s->address > ARCH_USER_END - s->memory_size) {
        return "it has an impossible address or size";
    }
    enum memory_rights rights = MEMORY_READ;
    if ((s->flags & FLAG_WRITE) != 0 && (s->flags & FLAG_EXECUTE) != 0) {
        return "it has memory that is both writable and executable";
    }
    if ((s->flags & FLAG_WRITE) != 0) {
        rights = MEMORY_WRITE;
    } else if ((s->flags & FLAG_EXECUTE) != 0) {
        rights = MEMORY_EXECUTE;
    }

    uint64_t start = s->address / PAGE_SIZE * PAGE_SIZE;
    uint64_t end = (s->address + s->memory_size + PAGE_SIZE - 1) / PAGE_SIZE * PAGE_SIZE;
    if (!process_add_memory(process, start, end - start, rights) ||
        !process_fill(process, s->address, file + s->offset, s->file_size)) {
        return "its memory is not available";
    }
    return NULL;
}

const char *elf_load(struct process *process, const void *file, size_t size,
                     uint64_t *start)
{
    const struct header *h = file;
    if (size < sizeof(*h) || !is_program(h)) {
        return "this is not a program for this system";
    }
    if (h->segment_size != sizeof(struct segment) || h->segments > size ||
        h->segment_count > (size - h->segments) / sizeof(struct segment)) {
        return "the file is incomplete";
    }

    const uint8_t *bytes = file;
    const struct segment *segments = (const struct segment *)(bytes + h->segments);
    for (size_t i = 0; i < h->segment_count; i++) {
        if (segments[i].type == SEGMENT_INTERPRETER) {
            return "it needs shared libraries, which do not exist yet";
        }
        if (segments[i].type != SEGMENT_LOAD || segments[i].memory_size == 0) {
            continue;
        }
        const char *error = load_segment(process, bytes, size, &segments[i]);
        if (error != NULL) {
            return error;
        }
    }
    *start = h->start;
    return NULL;
}
