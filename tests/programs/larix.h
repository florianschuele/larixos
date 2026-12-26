// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// The calls of the kernel for test programs in C.

#ifndef LARIX_TEST_PROGRAM_H
#define LARIX_TEST_PROGRAM_H

#include <stddef.h>
#include <stdint.h>

#include "syscall.h"

// The argument is the one from SYSCALL_PROCESS_START.
int main(const void *argument);

static inline int64_t system_call(uint64_t number, uint64_t a, uint64_t b, uint64_t c, uint64_t d)
{
    int64_t result;
    register uint64_t fourth __asm__("r10") = d;
    __asm__ volatile("syscall" : "=a"(result)
                     : "a"(number), "D"(a), "S"(b), "d"(c), "r"(fourth)
                     : "rcx", "r11", "memory");
    return result;
}

static inline size_t text_length(const char *text)
{
    size_t length = 0;
    while (text[length] != '\0') {
        length++;
    }
    return length;
}

// Prints several texts with a single call. Otherwise, the output of another program
// could appear between them.
static inline void print_all(const char *const *texts, size_t count)
{
    char line[LONGEST_PRINT];
    size_t length = 0;
    for (size_t i = 0; i < count; i++) {
        for (const char *c = texts[i]; *c != '\0' && length < sizeof(line); c++) {
            line[length++] = *c;
        }
    }
    system_call(SYSCALL_PRINT, (uintptr_t)line, length, 0, 0);
}

#define PRINT(...) \
    print_all((const char *const[]){__VA_ARGS__}, \
              sizeof((const char *const[]){__VA_ARGS__}) / sizeof(const char *))

// Writes a number as text into the buffer and returns where it starts.
enum { NUMBER_LENGTH = 21 };
static inline const char *number_text(uint64_t number, char buffer[NUMBER_LENGTH])
{
    size_t start = NUMBER_LENGTH - 1;
    buffer[start] = '\0';
    do {
        buffer[--start] = (char)('0' + number % 10);
        number /= 10;
    } while (number > 0);
    return buffer + start;
}

static inline void sleep(uint64_t nanoseconds)
{
    system_call(SYSCALL_SLEEP, nanoseconds, 0, 0, 0);
}

static inline int64_t close(uint64_t handle)
{
    return system_call(SYSCALL_CLOSE, handle, 0, 0, 0);
}

static inline int64_t create_memory(uint64_t size)
{
    return system_call(SYSCALL_MEMORY_CREATE, size, 0, 0, 0);
}

static inline int64_t map(uint64_t process, uint64_t memory, uint64_t address, uint64_t rights)
{
    return system_call(SYSCALL_MEMORY_MAP, process, memory, address, rights);
}

static inline int64_t unmap(uint64_t process, uint64_t address)
{
    return system_call(SYSCALL_MEMORY_UNMAP, process, address, 0, 0);
}

static inline int64_t create_process(const char *name)
{
    return system_call(SYSCALL_PROCESS_CREATE, (uintptr_t)name, text_length(name), 0, 0);
}

static inline int64_t give(uint64_t process, uint64_t handle, uint64_t rights,
                           uint64_t label)
{
    return system_call(SYSCALL_PROCESS_GIVE, process, handle, rights, label);
}

static inline int64_t start_process(uint64_t process, uint64_t address, uint64_t stack,
                                    uint64_t argument)
{
    return system_call(SYSCALL_PROCESS_START, process, address, stack, argument);
}

static inline int64_t set_priority(uint64_t process, uint64_t priority)
{
    return system_call(SYSCALL_PROCESS_PRIORITY, process, priority, 0, 0);
}

static inline int64_t wait(uint64_t process)
{
    return system_call(SYSCALL_PROCESS_WAIT, process, 0, 0, 0);
}

static inline int64_t end_process(uint64_t process)
{
    return system_call(SYSCALL_PROCESS_END, process, 0, 0, 0);
}

static inline int64_t watch_process(uint64_t process, uint64_t channel, uint64_t bits)
{
    return system_call(SYSCALL_PROCESS_WATCH, process, channel, bits, 0);
}

static inline int64_t create_channel(void)
{
    return system_call(SYSCALL_CHANNEL_CREATE, 0, 0, 0, 0);
}

static inline int64_t call(uint64_t channel, struct message *message, uint64_t time_limit)
{
    return system_call(SYSCALL_CALL, channel, (uintptr_t)message, time_limit, 0);
}

static inline int64_t receive(uint64_t channel, struct message *message, uint64_t time_limit)
{
    return system_call(SYSCALL_RECEIVE, channel, (uintptr_t)message, time_limit, 0);
}

static inline int64_t reply(uint64_t channel, uint64_t caller, const struct message *message)
{
    return system_call(SYSCALL_REPLY, channel, caller, (uintptr_t)message, 0);
}

static inline int64_t reply_and_receive(uint64_t channel, uint64_t caller,
                                        const struct message *message,
                                        struct message *next_message)
{
    return system_call(SYSCALL_REPLY_AND_RECEIVE, channel, caller, (uintptr_t)message,
                       (uintptr_t)next_message);
}

static inline int64_t notify(uint64_t channel, uint64_t bits)
{
    return system_call(SYSCALL_NOTIFY, channel, bits, 0, 0);
}

static inline int64_t ports_part(uint64_t ports, uint64_t first, uint64_t count)
{
    return system_call(SYSCALL_PORTS_PART, ports, first, count, 0);
}

static inline int64_t port_read(uint64_t ports, uint64_t port, uint64_t size)
{
    return system_call(SYSCALL_PORT_READ, ports, port, size, 0);
}

static inline int64_t port_write(uint64_t ports, uint64_t port, uint64_t size, uint64_t value)
{
    return system_call(SYSCALL_PORT_WRITE, ports, port, size, value);
}

static inline int64_t interrupt_part(uint64_t interrupts, uint64_t line)
{
    return system_call(SYSCALL_INTERRUPT_PART, interrupts, line, 0, 0);
}

static inline int64_t interrupt_bind(uint64_t interrupts, uint64_t channel, uint64_t bits)
{
    return system_call(SYSCALL_INTERRUPT_BIND, interrupts, channel, bits, 0);
}

static inline int64_t interrupt_allow(uint64_t interrupts)
{
    return system_call(SYSCALL_INTERRUPT_ALLOW, interrupts, 0, 0, 0);
}

static inline int64_t interrupt_message(uint64_t interrupts)
{
    return system_call(SYSCALL_INTERRUPT_MESSAGE, interrupts, 0, 0, 0);
}

static inline int64_t device_memory(uint64_t all, uint64_t physical, uint64_t size)
{
    return system_call(SYSCALL_DEVICE_MEMORY, all, physical, size, 0);
}

static inline int64_t device_buffer(uint64_t all, uint64_t size)
{
    return system_call(SYSCALL_DEVICE_BUFFER, all, size, 0, 0);
}

static inline int64_t physical_address(uint64_t memory)
{
    return system_call(SYSCALL_MEMORY_ADDRESS, memory, 0, 0, 0);
}

static inline uint64_t now(void)
{
    return (uint64_t)system_call(SYSCALL_TIME, 0, 0, 0, 0);
}

static inline uint64_t longest_block(void)
{
    return (uint64_t)system_call(SYSCALL_LONGEST_BLOCK, 0, 0, 0, 0);
}

// What the first byte of a message can ask the service "echo" for. All other values
// only come back.
enum {
    ECHO_LABEL = 1, // The label of the caller.
    ECHO_MEMORY,    // Double all numbers in the memory that is passed on.
    ECHO_NOTIFY,    // Send two notifications into the channel that is passed on.
    ECHO_SILENT,    // Never reply.
    ECHO_LATE,      // Reply after 100 milliseconds.
    ECHO_CRASH,
    ECHO_END,
};

#endif
