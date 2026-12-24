// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// Port access for programs that have the right to use a port.

#include <stdint.h>

#include "arch.h"
#include "io.h"

uint32_t arch_port_read(uint16_t port, unsigned size)
{
    switch (size) {
    case 1:
        return inb(port);
    case 2:
        return inw(port);
    default:
        return inl(port);
    }
}

void arch_port_write(uint16_t port, unsigned size, uint32_t value)
{
    switch (size) {
    case 1:
        outb(port, (uint8_t)value);
        break;
    case 2:
        outw(port, (uint16_t)value);
        break;
    default:
        outl(port, value);
        break;
    }
}
