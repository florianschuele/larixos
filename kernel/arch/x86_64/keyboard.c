// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// A simple driver for PS/2 keyboards. It is temporary: drivers belong outside
// the kernel, and this one moves out as soon as they can run there.

#include "keyboard.h"

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#include "apic.h"
#include "arch.h"
#include "interrupt.h"
#include "io.h"
#include "kprintf.h"
#include "scancode.h"
#include "thread.h"

enum {
    DATA_PORT = 0x60,
    STATUS_PORT = 0x64,  // When reading.
    COMMAND_PORT = 0x64, // When writing.
};

// Bits of the status.
enum {
    DATA_READY = 1 << 0,   // The controller has something for the CPU.
    BUSY = 1 << 1,         // It has not yet read what the CPU sent.
    FROM_MOUSE = 1 << 5,
    NO_CONTROLLER = 0xff,  // An empty port returns only ones.
};

enum {
    READ_SETTINGS = 0x20,
    WRITE_SETTINGS = 0x60,
    MOUSE_OFF = 0xa7,
    KEYBOARD_OFF = 0xad,
    KEYBOARD_ON = 0xae,
};

// Bits of the settings.
enum {
    KEYBOARD_INTERRUPT = 1 << 0,
    MOUSE_INTERRUPT = 1 << 1,
    KEYBOARD_DISABLED = 1 << 4,
    MOUSE_DISABLED = 1 << 5,
    TRANSLATE = 1 << 6, // Always deliver the codes that scancode.c knows.
};

enum { KEYBOARD_IRQ = 1 };

static struct keyboard_state state;

// Typed characters that nobody has read yet. The interrupt adds them at the
// end. If it is full, further ones are lost.
static char typed[64];
static size_t typed_count;
static struct wait_queue readers;

// Waits until the bits of the status have a value. Returns false if that takes
// too long.
static bool wait_for(uint8_t bits, uint8_t value)
{
    enum { MAX_TRIES = 100 * 1000 };

    for (int i = 0; i < MAX_TRIES; i++) {
        if ((inb(STATUS_PORT) & bits) == value) {
            return true;
        }
    }
    return false;
}

static bool send(uint16_t port, uint8_t value)
{
    if (!wait_for(BUSY, 0)) {
        return false;
    }
    outb(port, value);
    return true;
}

static void discard_data(void)
{
    enum { MAX_BYTES = 64 };

    for (int i = 0; i < MAX_BYTES && (inb(STATUS_PORT) & DATA_READY) != 0; i++) {
        inb(DATA_PORT);
    }
}

static bool set_up_controller(void)
{
    if (inb(STATUS_PORT) == NO_CONTROLLER) {
        return false;
    }

    // Both devices are off for the moment, so that a key press cannot be mistaken
    // for the settings.
    if (!send(COMMAND_PORT, KEYBOARD_OFF) || !send(COMMAND_PORT, MOUSE_OFF)) {
        return false;
    }
    discard_data();
    if (!send(COMMAND_PORT, READ_SETTINGS) || !wait_for(DATA_READY, DATA_READY)) {
        return false;
    }
    unsigned settings = inb(DATA_PORT);
    settings |= KEYBOARD_INTERRUPT | MOUSE_DISABLED | TRANSLATE;
    settings &= ~(unsigned)(MOUSE_INTERRUPT | KEYBOARD_DISABLED);
    return send(COMMAND_PORT, WRITE_SETTINGS) && send(DATA_PORT, (uint8_t)settings) &&
           send(COMMAND_PORT, KEYBOARD_ON);
}

void keyboard_init(void)
{
    if (!set_up_controller()) {
        kprintf("No keyboard found\n");
        return;
    }
    apic_connect(KEYBOARD_IRQ, KEYBOARD_VECTOR);
    // The controller interrupts only when new data arrives. A key pressed before
    // the line above would block it forever.
    discard_data();
    kprintf("Keyboard ready, US layout\n");
}

void keyboard_interrupt(void)
{
    uint8_t status = inb(STATUS_PORT);
    if ((status & DATA_READY) == 0) {
        return;
    }
    uint8_t code = inb(DATA_PORT);
    if ((status & FROM_MOUSE) != 0) {
        return;
    }
    char c = scancode_decode(&state, code);
    if (c != 0 && typed_count < sizeof(typed)) {
        typed[typed_count++] = c;
        thread_wake(&readers);
    }
}

char arch_read_key(void)
{
    while (typed_count == 0) {
        thread_wait(&readers);
    }
    char first = typed[0];
    typed_count--;
    for (size_t i = 0; i < typed_count; i++) {
        typed[i] = typed[i + 1];
    }
    return first;
}
