// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// Uses a device like a driver does: through handles for its ports and its interrupt
// line. The device is the clock chip that every PC has. It can interrupt many times
// per second, and it has only two ports.

#include "larix.h"

enum { ALL_PORTS = 1, ALL_INTERRUPTS = 2, DEVICE_MEMORY = 3 };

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
//
// A notification can also arrive when the device has nothing new, as for every
// driver: the device has interrupted once more between the two steps, and that was
// answered already. Such a notification is skipped.
static void expect_interrupt(uint64_t channel, uint64_t line, const char *what)
{
    const int MOST_EMPTY = 3;
    for (int empty = 0; empty <= MOST_EMPTY; empty++) {
        expect(receive(channel, &message, SECOND), RECEIVED_NOTIFICATION, what);
        expect((int64_t)message.bits, BITS, what);
        expect(interrupt_allow(line), 0, what);
        if (read_register(REGISTER_C) & INTERRUPT_REPEATING) {
            return;
        }
    }
    expect(0, 1, what);
}

static void test_interrupts(void)
{
    uint64_t channel = (uint64_t)create_channel();
    expect(interrupt_part(ALL_INTERRUPTS, 32), ERROR_BAD_ARGUMENT, "line that does not exist");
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

    // Without the handle, the line is free for someone else. An interrupt from just
    // before that can still be waiting.
    close(line);
    receive(channel, &message, 0);
    expect(receive(channel, &message, 100 * MILLISECOND), ERROR_TIME_OVER, "closed line");
    expect(interrupt_bind(same, channel, BITS), 0, "binding a free line");
    read_register(REGISTER_C);
    expect_interrupt(channel, same, "interrupt for the next handle");

    write_register(REGISTER_B, read_register(REGISTER_B) & (uint8_t)~INTERRUPT_REPEATING);
    write_register(REGISTER_A, rate);
    close(same);
    close(channel);
}

// A device on one of the later lines interrupts by sending a message. No device
// does that here. This only checks what a driver would have to tell its device.
static void test_messages(void)
{
    uint64_t line = (uint64_t)interrupt_part(ALL_INTERRUPTS, WIRED_LINES);
    expect(line > 0, 1, "line for messages");
    int64_t first = interrupt_message(line);
    expect(first >> 36, 0xfee, "address in a message");
    expect((first & 0xffff) > 0, 1, "value in a message");
    uint64_t next = (uint64_t)interrupt_part(ALL_INTERRUPTS, WIRED_LINES + 1);
    expect(interrupt_message(next) != first, 1, "another message for another line");
    uint64_t channel = (uint64_t)create_channel();
    expect(interrupt_bind(line, channel, BITS), 0, "binding a line for messages");
    expect(interrupt_allow(line), 0, "allowing a line for messages");
    close(channel);
    close(next);
    close(line);

    uint64_t wire = (uint64_t)interrupt_part(ALL_INTERRUPTS, CLOCK_LINE);
    expect(interrupt_message(wire), ERROR_BAD_ARGUMENT, "message for a wire");
    expect(interrupt_message(ALL_INTERRUPTS), ERROR_BAD_ARGUMENT, "message for all lines");
    expect(interrupt_message(clock), ERROR_BAD_HANDLE, "message for ports");
    close(wire);
}

#define REGISTERS 0x30000000ULL
#define BUFFER 0x38000000ULL

// The timer chip that every newer PC has. Its registers are in memory, and the
// first one never changes.
#define TIMER_CHIP 0xfed00000ULL

static void test_memory(void)
{
    expect(device_memory(DEVICE_MEMORY, 0x200000, 4096), ERROR_BAD_ADDRESS,
           "memory of the machine as a device");
    expect(device_memory(DEVICE_MEMORY, 0, 4096), ERROR_BAD_ADDRESS, "the first page");
    expect(device_memory(DEVICE_MEMORY, TIMER_CHIP + 8, 4096), ERROR_BAD_ADDRESS,
           "device in the middle of a page");
    expect(device_memory(DEVICE_MEMORY, 0xfffffffffffff000, 4096), ERROR_BAD_ADDRESS,
           "device behind all addresses");
    expect(device_memory(DEVICE_MEMORY, TIMER_CHIP, 0), ERROR_BAD_ARGUMENT, "empty device");
    expect(device_memory(DEVICE_MEMORY, TIMER_CHIP, UINT64_MAX), ERROR_BAD_ARGUMENT,
           "enormous device");
    expect(device_memory(ALL_PORTS, TIMER_CHIP, 4096), ERROR_BAD_HANDLE, "ports as memory");

    uint64_t registers = (uint64_t)device_memory(DEVICE_MEMORY, TIMER_CHIP, 4096);
    expect(registers > 0, 1, "registers of the timer chip");
    expect(map(HANDLE_SELF, registers, REGISTERS, MEMORY_EXECUTE), ERROR_NO_RIGHT,
           "running the registers of a device");
    expect(map(HANDLE_SELF, registers, REGISTERS, MEMORY_WRITE), 0, "mapping registers");
    // The upper half says how long one step of the chip takes. It is never 0.
    uint64_t first = *(volatile uint64_t *)REGISTERS;
    expect(first >> 32 != 0 && first >> 32 < 100000000, 1, "answer of the timer chip");
    // The kernel does not touch the registers of a device, whatever a program asks.
    expect(system_call(SYSCALL_PRINT, REGISTERS, 8, 0, 0), ERROR_BAD_ADDRESS,
           "printing the registers of a device");
    expect(physical_address(registers), ERROR_NO_RIGHT, "address of registers");
    expect(unmap(HANDLE_SELF, REGISTERS), 0, "unmapping registers");
    close(registers);

    // Memory for a device is normal memory, but the driver may learn where it is.
    expect(device_buffer(DEVICE_MEMORY, 0), ERROR_BAD_ARGUMENT, "empty buffer");
    expect(device_buffer(DEVICE_MEMORY, LARGEST_MEMORY + 1), ERROR_BAD_ARGUMENT, "huge buffer");
    uint64_t buffer = (uint64_t)device_buffer(DEVICE_MEMORY, 3 * 4096);
    uint64_t other = (uint64_t)device_buffer(DEVICE_MEMORY, 1);
    int64_t address = physical_address(buffer);
    expect(address > 0 && address % 4096 == 0, 1, "address of a buffer");
    expect(physical_address(other) != address, 1, "address of another buffer");
    expect(map(HANDLE_SELF, buffer, BUFFER, MEMORY_EXECUTE), ERROR_NO_RIGHT, "running a buffer");
    expect(map(HANDLE_SELF, buffer, BUFFER, MEMORY_WRITE), 0, "mapping a buffer");
    volatile uint64_t *content = (volatile uint64_t *)BUFFER;
    expect((int64_t)content[1000], 0, "empty buffer");
    content[1000] = 5;
    expect(unmap(HANDLE_SELF, BUFFER), 0, "unmapping a buffer");
    uint64_t weak = (uint64_t)give(HANDLE_SELF, buffer, RIGHT_READ | RIGHT_WRITE, 0);
    expect(physical_address(weak), ERROR_NO_RIGHT, "address without the right");
    uint64_t normal = (uint64_t)create_memory(4096);
    expect(physical_address(normal), ERROR_NO_RIGHT, "address of normal memory");
    close(normal);
    close(weak);
    close(other);
    close(buffer);
}

int main(const void *argument)
{
    (void)argument;
    test_ports();
    test_interrupts();
    test_messages();
    test_memory();
    close(clock);
    if (wrong == 0) {
        PRINT("devices: ports, interrupts and memory of devices work\n");
    }
    return wrong != 0;
}
