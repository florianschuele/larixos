// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0

#include "syscall_run.h"

#include <stddef.h>
#include <stdint.h>

#include "arch.h"
#include "boot.h"
#include "channel.h"
#include "device.h"
#include "kprintf.h"
#include "lock.h"
#include "memory.h"
#include "object.h"
#include "pages.h"
#include "process.h"
#include "screen.h"
#include "syscall.h"
#include "thread.h"

enum {
    ALL_MEMORY_RIGHTS = RIGHT_READ | RIGHT_WRITE | RIGHT_EXECUTE | RIGHT_GIVE,
    ALL_PROCESS_RIGHTS = RIGHT_CONTROL | RIGHT_GIVE,
    ALL_CHANNEL_RIGHTS = RIGHT_CALL | RIGHT_NOTIFY | RIGHT_RECEIVE | RIGHT_GIVE,
};

// Finds the object of a handle. Every call goes through here, so this is the place
// where the kernel decides what a program may do.
static int64_t find(uint64_t number, enum object_type type, uint32_t rights,
                    const struct handle **result)
{
    const struct handle *handle = handle_find(process_handles(process_current()), number);
    if (handle == NULL || handle->object->type != type) {
        return ERROR_BAD_HANDLE;
    }
    if ((handle->rights & rights) != rights) {
        return ERROR_NO_RIGHT;
    }
    *result = handle;
    return 0;
}

static int64_t find_process(uint64_t number, struct process **process)
{
    if (number == HANDLE_SELF) {
        *process = process_current();
        return 0;
    }
    const struct handle *handle;
    int64_t error = find(number, OBJECT_PROCESS, RIGHT_CONTROL, &handle);
    if (error == 0) {
        *process = (struct process *)handle->object;
    }
    return error;
}

static int64_t print(uint64_t address, uint64_t length)
{
    char text[LONGEST_PRINT];
    if (length > sizeof(text)) {
        return ERROR_BAD_ARGUMENT;
    }
    if (!process_read(process_current(), address, text, length)) {
        return ERROR_BAD_ADDRESS;
    }
    for (uint64_t i = 0; i < length; i++) {
        kprintf("%c", text[i]);
    }
    return 0;
}

// Adds a new object to the table of the current process. Afterwards, the table has
// the only reference.
static int64_t add_new(struct object *object, uint32_t rights)
{
    const struct handle handle = {.object = object, .rights = rights};
    int64_t number = handle_add(process_handles(process_current()), &handle);
    object_release(object);
    return number;
}

static int64_t create_memory(uint64_t size)
{
    if (size == 0 || size > LARGEST_MEMORY) {
        return ERROR_BAD_ARGUMENT;
    }
    struct memory *memory = memory_create((size + PAGE_SIZE - 1) / PAGE_SIZE);
    if (memory == NULL) {
        return ERROR_NO_MEMORY;
    }
    return add_new(&memory->object, ALL_MEMORY_RIGHTS);
}

static int64_t map_memory(uint64_t process_number, uint64_t memory_number,
                          uint64_t address, uint64_t rights)
{
    uint32_t needed = RIGHT_READ;
    if (rights == MEMORY_WRITE) {
        needed |= RIGHT_WRITE;
    } else if (rights == MEMORY_EXECUTE) {
        needed |= RIGHT_EXECUTE;
    } else if (rights != MEMORY_READ) {
        return ERROR_BAD_ARGUMENT;
    }

    struct process *process;
    const struct handle *memory;
    int64_t error = find_process(process_number, &process);
    if (error == 0) {
        error = find(memory_number, OBJECT_MEMORY, needed, &memory);
    }
    if (error != 0) {
        return error;
    }
    return process_map(process, (struct memory *)memory->object, address,
                       (enum memory_rights)rights);
}

static int64_t unmap_memory(uint64_t process_number, uint64_t address)
{
    struct process *process;
    int64_t error = find_process(process_number, &process);
    return error != 0 ? error : process_unmap(process, address);
}

static int64_t create_process(uint64_t name_address, uint64_t name_length)
{
    char name[LONGEST_NAME];
    if (name_length > sizeof(name)) {
        return ERROR_BAD_ARGUMENT;
    }
    if (!process_read(process_current(), name_address, name, name_length)) {
        return ERROR_BAD_ADDRESS;
    }
    struct process *process = process_create(name, name_length);
    if (process == NULL) {
        return ERROR_NO_MEMORY;
    }
    return add_new((struct object *)process, ALL_PROCESS_RIGHTS);
}

static int64_t give(uint64_t process_number, uint64_t number, uint64_t rights,
                    uint64_t label)
{
    struct process *process;
    int64_t error = find_process(process_number, &process);
    if (error != 0) {
        return error;
    }
    struct handle handle;
    error = handle_to_give(process_handles(process_current()), number, rights, label,
                           &handle);
    return error != 0 ? error : process_give(process, &handle);
}

static int64_t start(uint64_t process_number, uint64_t address, uint64_t stack,
                     uint64_t argument)
{
    struct process *process;
    int64_t error = find_process(process_number, &process);
    return error != 0 ? error : process_start(process, address, stack, argument);
}

static int64_t set_priority(uint64_t process_number, uint64_t priority)
{
    struct process *process;
    int64_t error = find_process(process_number, &process);
    return error != 0 ? error : process_set_priority(process, priority);
}

static int64_t wait(uint64_t process_number)
{
    struct process *process;
    int64_t error = find_process(process_number, &process);
    return error != 0 ? error : process_wait(process);
}

static int64_t end(uint64_t process_number)
{
    struct process *process;
    int64_t error = find_process(process_number, &process);
    return error != 0 ? error : process_end(process);
}

static int64_t watch(uint64_t process_number, uint64_t channel_number, uint64_t bits)
{
    struct process *process;
    const struct handle *channel;
    int64_t error = find_process(process_number, &process);
    if (error == 0) {
        error = find(channel_number, OBJECT_CHANNEL, RIGHT_NOTIFY, &channel);
    }
    return error != 0 ? error
                      : process_watch(process, (struct channel *)channel->object, bits);
}

static int64_t create_channel(void)
{
    struct channel *channel = channel_create();
    if (channel == NULL) {
        return ERROR_NO_MEMORY;
    }
    return add_new((struct object *)channel, ALL_CHANNEL_RIGHTS);
}

static int64_t call(uint64_t number, uint64_t message, uint64_t time_limit)
{
    const struct handle *handle;
    int64_t error = find(number, OBJECT_CHANNEL, RIGHT_CALL, &handle);
    return error != 0 ? error : channel_call((struct channel *)handle->object,
                                             handle->label, message, time_limit);
}

static int64_t receive(uint64_t number, uint64_t message, uint64_t time_limit)
{
    const struct handle *handle;
    int64_t error = find(number, OBJECT_CHANNEL, RIGHT_RECEIVE, &handle);
    return error != 0 ? error : channel_receive((struct channel *)handle->object, message,
                                                time_limit);
}

static int64_t reply(uint64_t number, uint64_t caller, uint64_t message)
{
    const struct handle *handle;
    int64_t error = find(number, OBJECT_CHANNEL, RIGHT_RECEIVE, &handle);
    return error != 0 ? error : channel_reply((struct channel *)handle->object, caller,
                                              message);
}

static int64_t reply_and_receive(uint64_t number, uint64_t caller, uint64_t message,
                                 uint64_t next_message)
{
    const struct handle *handle;
    int64_t error = find(number, OBJECT_CHANNEL, RIGHT_RECEIVE, &handle);
    if (error != 0) {
        return error;
    }
    struct channel *channel = (struct channel *)handle->object;
    error = channel_reply(channel, caller, message);
    return error != 0 ? error : channel_receive(channel, next_message, TIME_FOREVER);
}

static int64_t notify(uint64_t number, uint64_t bits)
{
    const struct handle *handle;
    int64_t error = find(number, OBJECT_CHANNEL, RIGHT_NOTIFY, &handle);
    return error != 0 ? error : channel_notify((struct channel *)handle->object, bits);
}

// Adds a part of ports or interrupt lines to the table, with the rights of the whole.
static int64_t add_part(int64_t error, struct object *part, const struct handle *whole)
{
    return error != 0 ? error : add_new(part, whole->rights);
}

static int64_t ports_part_of(uint64_t number, uint64_t first, uint64_t count)
{
    const struct handle *handle;
    int64_t error = find(number, OBJECT_PORTS, 0, &handle);
    if (error != 0) {
        return error;
    }
    struct ports *part = NULL;
    error = ports_part((struct ports *)handle->object, first, count, &part);
    return add_part(error, (struct object *)part, handle);
}

static int64_t port_read(uint64_t number, uint64_t port, uint64_t size)
{
    const struct handle *handle;
    int64_t error = find(number, OBJECT_PORTS, RIGHT_READ, &handle);
    return error != 0 ? error : ports_read((struct ports *)handle->object, port, size);
}

static int64_t port_write(uint64_t number, uint64_t port, uint64_t size, uint64_t value)
{
    const struct handle *handle;
    int64_t error = find(number, OBJECT_PORTS, RIGHT_WRITE, &handle);
    return error != 0 ? error
                      : ports_write((struct ports *)handle->object, port, size, value);
}

// Whether a handle is the one for all ports, for reading and writing. Who has that
// can do everything with the machine, so it also stands for the right to switch it
// off and to see and end every process.
static int64_t allows_everything(uint64_t number)
{
    const struct handle *handle;
    int64_t error = find(number, OBJECT_PORTS, RIGHT_READ | RIGHT_WRITE, &handle);
    if (error != 0) {
        return error;
    }
    return ports_are_all((struct ports *)handle->object) ? 0 : ERROR_NO_RIGHT;
}

static int64_t power_off(uint64_t number)
{
    int64_t error = allows_everything(number);
    if (error != 0) {
        return error;
    }
    arch_power_off();
}

static int64_t process_info(uint64_t number, uint64_t after, uint64_t address)
{
    int64_t error = allows_everything(number);
    if (error != 0) {
        return error;
    }
    struct process_info info;
    if (!process_info_after(after, &info)) {
        return 0;
    }
    return process_write(process_current(), address, &info, sizeof(info)) ? 1
                                                                          : ERROR_BAD_ADDRESS;
}

static int64_t end_number(uint64_t number, uint64_t process)
{
    int64_t error = allows_everything(number);
    return error != 0 ? error : process_end_number(process);
}

static int64_t interrupt_part_of(uint64_t number, uint64_t line)
{
    const struct handle *handle;
    int64_t error = find(number, OBJECT_INTERRUPTS, 0, &handle);
    if (error != 0) {
        return error;
    }
    struct interrupts *part = NULL;
    error = interrupts_part((struct interrupts *)handle->object, line, &part);
    return add_part(error, (struct object *)part, handle);
}

static int64_t interrupt_bind(uint64_t number, uint64_t channel_number, uint64_t bits)
{
    const struct handle *handle;
    const struct handle *channel;
    int64_t error = find(number, OBJECT_INTERRUPTS, RIGHT_CONTROL, &handle);
    if (error == 0) {
        error = find(channel_number, OBJECT_CHANNEL, RIGHT_NOTIFY, &channel);
    }
    return error != 0 ? error
                      : interrupts_bind((struct interrupts *)handle->object,
                                        (struct channel *)channel->object, bits);
}

static int64_t interrupt_allow(uint64_t number)
{
    const struct handle *handle;
    int64_t error = find(number, OBJECT_INTERRUPTS, RIGHT_CONTROL, &handle);
    return error != 0 ? error : interrupts_allow((struct interrupts *)handle->object);
}

static int64_t interrupt_message(uint64_t number)
{
    const struct handle *handle;
    int64_t error = find(number, OBJECT_INTERRUPTS, RIGHT_CONTROL, &handle);
    return error != 0 ? error : interrupts_message((struct interrupts *)handle->object);
}

static int64_t device_memory(uint64_t number, uint64_t physical, uint64_t size)
{
    const struct handle *handle;
    int64_t error = find(number, OBJECT_DEVICE_MEMORY, 0, &handle);
    struct memory *memory = NULL;
    if (error == 0) {
        error = device_memory_part(physical, size, &memory);
    }
    return error != 0 ? error : add_new(&memory->object,
                                        RIGHT_READ | RIGHT_WRITE | RIGHT_GIVE);
}

static int64_t screen_take(uint64_t number, uint64_t address)
{
    const struct handle *handle;
    int64_t error = find(number, OBJECT_DEVICE_MEMORY, 0, &handle);
    if (error != 0) {
        return error;
    }
    const struct screen *screen = screen_lend();
    if (screen == NULL) {
        return ERROR_WRONG_STATE;
    }
    struct screen_info info = {
        .width = screen->width,
        .height = screen->height,
        .stride = screen->stride,
        .red_shift = screen->red_shift,
        .green_shift = screen->green_shift,
        .blue_shift = screen->blue_shift,
    };
    uint64_t size = screen->stride * screen->height * sizeof(uint32_t);
    struct memory *memory =
        memory_from_device(memory_address((const void *)screen->pixels), (size + PAGE_SIZE - 1) / PAGE_SIZE);
    if (memory == NULL) {
        return ERROR_NO_MEMORY;
    }
    if (!process_write(process_current(), address, &info, sizeof(info))) {
        object_release(&memory->object);
        return ERROR_BAD_ADDRESS;
    }
    return add_new(&memory->object, RIGHT_READ | RIGHT_WRITE | RIGHT_GIVE);
}

static int64_t device_buffer(uint64_t number, uint64_t size)
{
    const struct handle *handle;
    int64_t error = find(number, OBJECT_DEVICE_MEMORY, 0, &handle);
    struct memory *memory = NULL;
    if (error == 0) {
        error = device_memory_buffer(size, &memory);
    }
    return error != 0 ? error
                      : add_new(&memory->object, RIGHT_READ | RIGHT_WRITE | RIGHT_GIVE |
                                                     RIGHT_ADDRESS);
}

static int64_t memory_address_of(uint64_t number)
{
    const struct handle *handle;
    int64_t error = find(number, OBJECT_MEMORY, RIGHT_ADDRESS, &handle);
    return error != 0 ? error : (int64_t)((struct memory *)handle->object)->physical;
}

int64_t syscall_run(uint64_t number, const uint64_t arguments[4])
{
    const uint64_t *a = arguments;
    switch (number) {
    case SYSCALL_EXIT:
        process_exit((int64_t)(a[0] & 0xff));
    case SYSCALL_PRINT:
        return print(a[0], a[1]);
    case SYSCALL_SLEEP:
        thread_sleep(a[0]);
        return 0;
    case SYSCALL_CLOSE:
        return handle_remove(process_handles(process_current()), a[0]);
    case SYSCALL_MEMORY_CREATE:
        return create_memory(a[0]);
    case SYSCALL_MEMORY_MAP:
        return map_memory(a[0], a[1], a[2], a[3]);
    case SYSCALL_MEMORY_UNMAP:
        return unmap_memory(a[0], a[1]);
    case SYSCALL_PROCESS_CREATE:
        return create_process(a[0], a[1]);
    case SYSCALL_PROCESS_GIVE:
        return give(a[0], a[1], a[2], a[3]);
    case SYSCALL_PROCESS_START:
        return start(a[0], a[1], a[2], a[3]);
    case SYSCALL_PROCESS_PRIORITY:
        return set_priority(a[0], a[1]);
    case SYSCALL_PROCESS_WAIT:
        return wait(a[0]);
    case SYSCALL_PROCESS_END:
        return end(a[0]);
    case SYSCALL_PROCESS_WATCH:
        return watch(a[0], a[1], a[2]);
    case SYSCALL_CHANNEL_CREATE:
        return create_channel();
    case SYSCALL_CALL:
        return call(a[0], a[1], a[2]);
    case SYSCALL_RECEIVE:
        return receive(a[0], a[1], a[2]);
    case SYSCALL_REPLY:
        return reply(a[0], a[1], a[2]);
    case SYSCALL_REPLY_AND_RECEIVE:
        return reply_and_receive(a[0], a[1], a[2], a[3]);
    case SYSCALL_NOTIFY:
        return notify(a[0], a[1]);
    case SYSCALL_PORTS_PART:
        return ports_part_of(a[0], a[1], a[2]);
    case SYSCALL_PORT_READ:
        return port_read(a[0], a[1], a[2]);
    case SYSCALL_PORT_WRITE:
        return port_write(a[0], a[1], a[2], a[3]);
    case SYSCALL_INTERRUPT_PART:
        return interrupt_part_of(a[0], a[1]);
    case SYSCALL_INTERRUPT_BIND:
        return interrupt_bind(a[0], a[1], a[2]);
    case SYSCALL_INTERRUPT_ALLOW:
        return interrupt_allow(a[0]);
    case SYSCALL_INTERRUPT_MESSAGE:
        return interrupt_message(a[0]);
    case SYSCALL_DEVICE_MEMORY:
        return device_memory(a[0], a[1], a[2]);
    case SYSCALL_DEVICE_BUFFER:
        return device_buffer(a[0], a[1]);
    case SYSCALL_MEMORY_ADDRESS:
        return memory_address_of(a[0]);
    case SYSCALL_TIME:
        return (int64_t)arch_uptime_ns();
    case SYSCALL_LONGEST_BLOCK:
        return (int64_t)kernel_longest_hold();
    case SYSCALL_POWER_OFF:
        return power_off(a[0]);
    case SYSCALL_PROCESS_INFO:
        return process_info(a[0], a[1], a[2]);
    case SYSCALL_PROCESS_END_NUMBER:
        return end_number(a[0], a[1]);
    case SYSCALL_SCREEN_TAKE:
        return screen_take(a[0], a[1]);
    default:
        return ERROR_UNKNOWN_CALL;
    }
}
