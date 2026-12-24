// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// Uses a device like a driver does: through handles for its ports and its interrupt
// line. The device is the clock chip that every PC has. It can interrupt many times
// per second, and it has only two ports.

#include "larix.h"

enum { ALL_PORTS = 1, ALL_INTERRUPTS = 2 };

// The first port selects one of the registers of the chip, the second one gives
// access to it.
enum { CLOCK_PORTS = 0x70, CLOCK_PORT_COUNT = 2, CLOCK_LINE = 8 };
enum { SELECT = 0x70, DATA = 0x71 };
enum { REGISTER_A = 0x0a, REGISTER_B = 0x0b, REGISTER_C = 0x0c, REGISTER_D = 0x0d };
enum {
    RATE_MASK = 0x0f,
    RATE_64_PER_SECOND = 0x0a,
    INTERRUPT_REPEATING = 1 << 6, // In register B, and reported in register C.
    BATTERY_GOOD = 1 << 7,        // In register D.
};

enum { BITS = 1 << 2 };

static int wrong;

static void expect(int64_t result, int64_t expected, const char *what)
{
    if (result != expected) {
        PRINT("devices: WRONG RESULT for ", what, "\n");
        wrong++;
    }
}

static uint64_t clock;

static uint8_t read_register(uint8_t number)
{
    port_write(clock, SELECT, 1, number);
    return (uint8_t)port_read(clock, DATA, 1);
}

static void write_register(uint8_t number, uint8_t value)
{
    port_write(clock, SELECT, 1, number);
    port_write(clock, DATA, 1, value);
}

static void test_ports(void)
{
    expect(ports_part(ALL_PORTS, 0xffff, 2), ERROR_BAD_ARGUMENT, "ports behind the last one");
    expect(ports_part(ALL_PORTS, 0x70, 0), ERROR_BAD_ARGUMENT, "no ports");
    expect(ports_part(ALL_PORTS, UINT64_MAX, 2), ERROR_BAD_ARGUMENT, "enormous port");
    expect(ports_part(ALL_PORTS, 0x70, UINT64_MAX), ERROR_BAD_ARGUMENT, "enormous count");
    expect(ports_part(ALL_INTERRUPTS, 0x70, 2), ERROR_BAD_HANDLE, "lines as ports");

    clock = (uint64_t)ports_part(ALL_PORTS, CLOCK_PORTS, CLOCK_PORT_COUNT);
    expect(clock > 0, 1, "ports of the clock");
    expect(ports_part(clock, 0x60, 1), ERROR_BAD_ARGUMENT, "ports outside of a part");
    expect(ports_part(clock, 0x71, 2), ERROR_BAD_ARGUMENT, "ports over the end of a part");
    int64_t second = ports_part(clock, 0x71, 1);
    expect(second > 0, 1, "part of a part");
    expect(port_read((uint64_t)second, 0x70, 1), ERROR_BAD_ARGUMENT, "port before a part");
    close((uint64_t)second);

    expect(port_read(clock, 0x72, 1), ERROR_BAD_ARGUMENT, "port behind a part");
    expect(port_read(clock, 0x71, 2), ERROR_BAD_ARGUMENT, "value over the end of a part");
    expect(port_read(clock, 0x70, 3), ERROR_BAD_ARGUMENT, "size of a value");
    expect(port_write(clock, 0x6f, 1, 0), ERROR_BAD_ARGUMENT, "writing outside of a part");
    expect(port_read(ALL_INTERRUPTS, 0x70, 1), ERROR_BAD_HANDLE, "reading from lines");

    uint64_t reading = (uint64_t)give(HANDLE_SELF, clock, RIGHT_READ, 0);
    expect(port_write(reading, SELECT, 1, REGISTER_D), ERROR_NO_RIGHT,
           "writing without the right");
    expect(port_read(reading, DATA, 1) >= 0, 1, "reading with the right");
    close(reading);

    expect(read_register(REGISTER_D) & BATTERY_GOOD, BATTERY_GOOD, "answer of the clock");
}

static struct message message;

// Waits for the next interrupt and handles it like a driver: first allow the line
// again, then ask the device. In the other order, an interrupt between the two
// steps would be lost.
static void expect_interrupt(uint64_t channel, uint64_t line, const char *what)
{
    expect(receive(channel, &message, SECOND), RECEIVED_NOTIFICATION, what);
    expect((int64_t)message.bits, BITS, what);
    expect(interrupt_allow(line), 0, what);
    expect(read_register(REGISTER_C) & INTERRUPT_REPEATING, INTERRUPT_REPEATING, what);
}

static void test_interrupts(void)
{
    uint64_t channel = (uint64_t)create_channel();
    expect(interrupt_part(ALL_INTERRUPTS, 16), ERROR_BAD_ARGUMENT, "line that does not exist");
    expect(interrupt_part(ALL_INTERRUPTS, UINT64_MAX), ERROR_BAD_ARGUMENT, "enormous line");
    expect(interrupt_part(ALL_PORTS, CLOCK_LINE), ERROR_BAD_HANDLE, "ports as lines");
    expect(interrupt_bind(ALL_INTERRUPTS, channel, BITS), ERROR_BAD_ARGUMENT,
           "binding all lines at once");

    uint64_t line = (uint64_t)interrupt_part(ALL_INTERRUPTS, CLOCK_LINE);
    expect(line > 0, 1, "line of the clock");
    expect(interrupt_part(line, CLOCK_LINE + 1), ERROR_BAD_ARGUMENT, "another line");
    expect(interrupt_allow(line), ERROR_WRONG_STATE, "allowing before binding");
    expect(interrupt_bind(line, channel, 0), ERROR_BAD_ARGUMENT, "binding without bits");
    expect(interrupt_bind(line, clock, BITS), ERROR_BAD_HANDLE, "binding to ports");
    uint64_t calling = (uint64_t)give(HANDLE_SELF, channel, RIGHT_CALL, 0);
    expect(interrupt_bind(line, calling, BITS), ERROR_NO_RIGHT, "binding without the right");
    close(calling);
    uint64_t weak = (uint64_t)give(HANDLE_SELF, line, RIGHT_GIVE, 0);
    expect(interrupt_bind(weak, channel, BITS), ERROR_NO_RIGHT, "binding a line without the right");
    close(weak);

    expect(interrupt_bind(line, channel, BITS), 0, "binding");
    uint64_t same = (uint64_t)interrupt_part(ALL_INTERRUPTS, CLOCK_LINE);
    expect(interrupt_bind(same, channel, BITS), ERROR_WRONG_STATE, "binding a line twice");

    // The chip interrupts 64 times per second from here on. Reading register C
    // tells it that the interrupt was noticed. Without that, no further one comes.
    uint8_t rate = read_register(REGISTER_A);
    write_register(REGISTER_A, (uint8_t)((rate & ~RATE_MASK) | RATE_64_PER_SECOND));
    write_register(REGISTER_B, read_register(REGISTER_B) | INTERRUPT_REPEATING);
    read_register(REGISTER_C);
    for (int i = 0; i < 5; i++) {
        expect_interrupt(channel, line, "interrupt of the clock");
    }

    // As long as the program does not allow the line again, it stays quiet.
    expect(receive(channel, &message, SECOND), RECEIVED_NOTIFICATION, "one more interrupt");
    read_register(REGISTER_C);
    expect(receive(channel, &message, 100 * MILLISECOND), ERROR_TIME_OVER, "blocked line");
    expect(interrupt_allow(line), 0, "allowing");
    read_register(REGISTER_C);
    expect_interrupt(channel, line, "interrupt after allowing");

    // Without the handle, the line is free for someone else.
    close(line);
    expect(receive(channel, &message, 100 * MILLISECOND), ERROR_TIME_OVER, "closed line");
    expect(interrupt_bind(same, channel, BITS), 0, "binding a free line");
    read_register(REGISTER_C);
    expect_interrupt(channel, same, "interrupt for the next handle");

    write_register(REGISTER_B, read_register(REGISTER_B) & (uint8_t)~INTERRUPT_REPEATING);
    write_register(REGISTER_A, rate);
    close(same);
    close(channel);
}

int main(const void *argument)
{
    (void)argument;
    test_ports();
    test_interrupts();
    close(clock);
    if (wrong == 0) {
        PRINT("devices: ports and interrupts work\n");
    }
    return wrong != 0;
}
