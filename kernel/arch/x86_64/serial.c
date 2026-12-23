// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// Output on the first serial port of a PC (COM1), a 16550 UART. The driver
// polls and uses no interrupts, so it works at any time, even during a crash.

#include <stdint.h>

#include "arch.h"
#include "io.h"

enum {
    COM1 = 0x3f8,

    // Registers. The first two set the speed while DIVISOR_ACCESS is on.
    DATA = COM1 + 0,
    INTERRUPT_ENABLE = COM1 + 1,
    DIVISOR_LOW = COM1 + 0,
    DIVISOR_HIGH = COM1 + 1,
    FIFO_CONTROL = COM1 + 2,
    LINE_CONTROL = COM1 + 3,
    MODEM_CONTROL = COM1 + 4,
    LINE_STATUS = COM1 + 5,
};

enum {
    FIFO_ENABLE_AND_CLEAR = 0x07,
    EIGHT_BITS_NO_PARITY = 0x03,
    DIVISOR_ACCESS = 0x80,
    READY_FOR_DATA = 0x03,
    TRANSMIT_EMPTY = 0x20,
};

void arch_serial_init(void)
{
    outb(INTERRUPT_ENABLE, 0);

    // 115200 bits per second divided by 1.
    outb(LINE_CONTROL, DIVISOR_ACCESS);
    outb(DIVISOR_LOW, 1);
    outb(DIVISOR_HIGH, 0);

    outb(LINE_CONTROL, EIGHT_BITS_NO_PARITY);
    outb(FIFO_CONTROL, FIFO_ENABLE_AND_CLEAR);
    outb(MODEM_CONTROL, READY_FOR_DATA);

    // The firmware uses the port as well and may leave the cursor on top of
    // old text. This sequence clears the terminal from the cursor onwards.
    for (const char *c = "\033[J"; *c != '\0'; c++) {
        arch_serial_put(*c);
    }
}

void arch_serial_put(char c)
{
    // If the machine has no serial port, all bits read as 1 and the loop ends
    // at once.
    while ((inb(LINE_STATUS) & TRANSMIT_EMPTY) == 0) {
    }
    outb(DATA, (uint8_t)c);
}
