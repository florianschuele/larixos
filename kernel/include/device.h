// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// Access to devices for programs. The kernel knows no devices. It only keeps apart
// who may use which ports and which interrupt lines. The first program gets a
// handle for all ports and one for all lines, and makes narrower ones from them for
// each driver. All functions need the kernel lock. Those that return a number return
// an error from syscall.h if they fail.

#ifndef LARIX_DEVICE_H
#define LARIX_DEVICE_H

#include <stdint.h>

#include "channel.h"

struct ports;
struct interrupts;

// Create an object with one reference, for some ports or lines in a row. Return NULL
// if there is not enough memory.
struct ports *ports_create(uint64_t first, uint64_t count);
struct interrupts *interrupts_create(uint64_t first, uint64_t count);

// Create an object for a part of what another one covers.
int64_t ports_part(const struct ports *ports, uint64_t first, uint64_t count,
                   struct ports **part);
int64_t interrupts_part(const struct interrupts *interrupts, uint64_t line,
                        struct interrupts **part);

// Read and write a value of 1, 2 or 4 bytes. Reading returns the value.
int64_t ports_read(const struct ports *ports, uint64_t port, uint64_t size);
int64_t ports_write(const struct ports *ports, uint64_t port, uint64_t size,
                    uint64_t value);

// From now on, an interrupt on the line sends these bits into the channel. Only
// possible for a single line, and only for one object per line at a time.
int64_t interrupts_bind(struct interrupts *interrupts, struct channel *channel,
                        uint64_t bits);

// After each interrupt, the line stays blocked until this is called. So a driver
// that does not keep up cannot be interrupted again and again.
int64_t interrupts_allow(const struct interrupts *interrupts);

// Called by the CPU-specific code for an interrupt on a line, which it has blocked.
void device_interrupt(uint32_t line);

// Called when nothing refers to the object any more.
void ports_destroy(struct ports *ports);
void interrupts_destroy(struct interrupts *interrupts);

#endif
