// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

#include "device.h"

#include <stddef.h>
#include <stdint.h>

#include "arch.h"
#include "channel.h"
#include "heap.h"
#include "memory.h"
#include "object.h"
#include "pages.h"
#include "syscall.h"

struct ports {
    struct object object;
    uint64_t first;
    uint64_t count;
};

struct interrupts {
    struct object object;
    uint64_t first;
    uint64_t count;
    struct channel *channel; // Gets the notifications. NULL if nobody has asked.
    uint64_t bits;
};

// It has no content: holding a handle for it is what counts.
struct device_memory {
    struct object object;
};

// Who gets the interrupts of each line.
static struct interrupts *bound[ARCH_INTERRUPT_LINES];

// Whether a part is inside the whole, for numbers of any size.
static bool inside(uint64_t first, uint64_t count, uint64_t whole_first,
                   uint64_t whole_count)
{
    return first >= whole_first && count >= 1 && count <= whole_count &&
           first - whole_first <= whole_count - count;
}

struct ports *ports_create(uint64_t first, uint64_t count)
{
    struct ports *ports = heap_allocate(sizeof(*ports));
    if (ports != NULL) {
        *ports = (struct ports){
            .object = {.type = OBJECT_PORTS, .references = 1},
            .first = first,
            .count = count,
        };
    }
    return ports;
}

struct interrupts *interrupts_create(uint64_t first, uint64_t count)
{
    struct interrupts *interrupts = heap_allocate(sizeof(*interrupts));
    if (interrupts != NULL) {
        *interrupts = (struct interrupts){
            .object = {.type = OBJECT_INTERRUPTS, .references = 1},
            .first = first,
            .count = count,
        };
    }
    return interrupts;
}

struct device_memory *device_memory_create(void)
{
    struct device_memory *all = heap_allocate(sizeof(*all));
    if (all != NULL) {
        all->object = (struct object){.type = OBJECT_DEVICE_MEMORY, .references = 1};
    }
    return all;
}

int64_t device_memory_part(uint64_t physical, uint64_t size, struct memory **part)
{
    if (size == 0 || size > LARGEST_MEMORY) {
        return ERROR_BAD_ARGUMENT;
    }
    uint64_t pages = (size + PAGE_SIZE - 1) / PAGE_SIZE;
    if (physical % PAGE_SIZE != 0 || physical > ARCH_LAST_PHYSICAL - pages * PAGE_SIZE ||
        pages_overlap_memory(physical, pages * PAGE_SIZE)) {
        return ERROR_BAD_ADDRESS;
    }
    *part = memory_from_device(physical, pages);
    return *part != NULL ? 0 : ERROR_NO_MEMORY;
}

int64_t device_memory_buffer(uint64_t size, struct memory **buffer)
{
    if (size == 0 || size > LARGEST_MEMORY) {
        return ERROR_BAD_ARGUMENT;
    }
    *buffer = memory_create((size + PAGE_SIZE - 1) / PAGE_SIZE);
    return *buffer != NULL ? 0 : ERROR_NO_MEMORY;
}

int64_t ports_part(const struct ports *ports, uint64_t first, uint64_t count,
                   struct ports **part)
{
    if (!inside(first, count, ports->first, ports->count)) {
        return ERROR_BAD_ARGUMENT;
    }
    *part = ports_create(first, count);
    return *part != NULL ? 0 : ERROR_NO_MEMORY;
}

int64_t interrupts_part(const struct interrupts *interrupts, uint64_t line,
                        struct interrupts **part)
{
    if (!inside(line, 1, interrupts->first, interrupts->count)) {
        return ERROR_BAD_ARGUMENT;
    }
    *part = interrupts_create(line, 1);
    return *part != NULL ? 0 : ERROR_NO_MEMORY;
}

static bool usable(const struct ports *ports, uint64_t port, uint64_t size)
{
    return (size == 1 || size == 2 || size == 4) &&
           inside(port, size, ports->first, ports->count);
}

int64_t ports_read(const struct ports *ports, uint64_t port, uint64_t size)
{
    if (!usable(ports, port, size)) {
        return ERROR_BAD_ARGUMENT;
    }
    return arch_port_read((uint16_t)port, (unsigned)size);
}

bool ports_are_all(const struct ports *ports)
{
    return ports->first == 0 && ports->count == ARCH_PORTS;
}

int64_t ports_write(const struct ports *ports, uint64_t port, uint64_t size,
                    uint64_t value)
{
    if (!usable(ports, port, size)) {
        return ERROR_BAD_ARGUMENT;
    }
    arch_port_write((uint16_t)port, (unsigned)size, (uint32_t)value);
    return 0;
}

int64_t interrupts_bind(struct interrupts *interrupts, struct channel *channel,
                        uint64_t bits)
{
    if (interrupts->count != 1 || bits == 0) {
        return ERROR_BAD_ARGUMENT;
    }
    uint32_t line = (uint32_t)interrupts->first;
    if (bound[line] != NULL && bound[line] != interrupts) {
        return ERROR_WRONG_STATE;
    }
    if (bound[line] == NULL) {
        arch_interrupt_connect(line);
    }
    object_keep((struct object *)channel);
    if (interrupts->channel != NULL) {
        object_release((struct object *)interrupts->channel);
    }
    interrupts->channel = channel;
    interrupts->bits = bits;
    bound[line] = interrupts;
    arch_interrupt_allow(line);
    return 0;
}

int64_t interrupts_allow(const struct interrupts *interrupts)
{
    if (interrupts->channel == NULL) {
        return ERROR_WRONG_STATE;
    }
    arch_interrupt_allow((uint32_t)interrupts->first);
    return 0;
}

int64_t interrupts_message(const struct interrupts *interrupts)
{
    uint64_t message = interrupts->count == 1 ? arch_interrupt_message(
                                                    (uint32_t)interrupts->first)
                                              : 0;
    return message != 0 ? (int64_t)message : ERROR_BAD_ARGUMENT;
}

void device_interrupt(uint32_t line)
{
    if (bound[line] != NULL) {
        // If nobody can receive any more, the line simply stays blocked.
        channel_notify(bound[line]->channel, bound[line]->bits);
    }
}

void ports_destroy(struct ports *ports)
{
    heap_free(ports);
}

void device_memory_destroy(struct device_memory *all)
{
    heap_free(all);
}

void interrupts_destroy(struct interrupts *interrupts)
{
    if (interrupts->channel != NULL) {
        arch_interrupt_block((uint32_t)interrupts->first);
        bound[interrupts->first] = NULL;
        object_release((struct object *)interrupts->channel);
    }
    heap_free(interrupts);
}
