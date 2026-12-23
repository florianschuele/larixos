// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// A kernel with threads that sleep and wait for each other. The build links it
// in place of kernel/main.c.

#include <stddef.h>
#include <stdint.h>

#include "arch.h"
#include "boot.h"
#include "kprintf.h"
#include "lock.h"
#include "pages.h"
#include "panic.h"
#include "syscall.h"
#include "thread.h"

static void create(const char *name, unsigned priority, thread_function *function,
                   uintptr_t argument)
{
    if (!thread_create(name, priority, function, (void *)argument)) {
        panic("not enough memory for a thread");
    }
}

// The order in which things happen, one letter each.
static char order[20];
static size_t length;

static void record(char c)
{
    if (length < sizeof(order) - 1) {
        order[length++] = c;
    }
}

static void print_order(const char *what)
{
    kprintf("%s: %s\n", what, order);
    for (size_t i = 0; i < sizeof(order); i++) {
        order[i] = '\0';
    }
    length = 0;
}

static void sleep_and_record(void *argument)
{
    uintptr_t tens = (uintptr_t)argument;
    thread_sleep(tens * 10 * MILLISECOND);
    record((char)('0' + tens));
}

static void test_sleep(void)
{
    // Each round starts at another moment between two interrupts of the timer.
    int too_short = 0;
    for (uint64_t ms = 0; ms < 30; ms++) {
        uint64_t duration = ms * MILLISECOND + 1;
        uint64_t start = arch_uptime_ns() + ms % 10 * MILLISECOND;
        while (arch_uptime_ns() < start) {
        }
        uint64_t before = arch_uptime_ns();
        thread_sleep(duration);
        too_short += arch_uptime_ns() - before < duration;
    }
    kprintf("%d times too short\n", too_short);

    create("sleeper", PRIORITY_NORMAL, sleep_and_record, 9);
    create("sleeper", PRIORITY_NORMAL, sleep_and_record, 3);
    create("sleeper", PRIORITY_NORMAL, sleep_and_record, 6);
    create("sleeper", PRIORITY_NORMAL, sleep_and_record, 0);
    thread_sleep(150 * MILLISECOND);
    print_order("Order of waking");
}

static struct wait_queue event;

static void wait_for_event(void *argument)
{
    (void)argument;
    record('w');
    thread_wait(&event);
    record('h');
}

// A woken thread with a higher priority starts when the lock is released.
static void test_priority(void)
{
    create("high", PRIORITY_HIGH, wait_for_event, 0);
    record('1');
    thread_yield();
    record('2');
    thread_wake(&event);
    record('3');
    kernel_unlock();
    kernel_lock();
    record('4');
    print_order("High priority after waking");
}

// Several producers and consumers share a small buffer. Every item must arrive
// exactly once.
enum { PRODUCERS = 3, CONSUMERS = 4, MAX_ITEMS = 90000, SLOTS = 7 };

static uint32_t buffer[SLOTS];
static size_t first;
static size_t used;
static struct wait_queue not_empty;
static struct wait_queue not_full;
static struct wait_queue all_done;
static uint8_t arrived[MAX_ITEMS];
static size_t expected;
static size_t total;

static void put(uint32_t item)
{
    while (used == SLOTS) {
        thread_wait(&not_full);
    }
    buffer[(first + used) % SLOTS] = item;
    used++;
    thread_wake(&not_empty);
}

static uint32_t get(void)
{
    while (used == 0) {
        thread_wait(&not_empty);
    }
    uint32_t item = buffer[first];
    first = (first + 1) % SLOTS;
    used--;
    thread_wake(&not_full);
    return item;
}

// Work that differs from item to item, so that sometimes one side is faster and
// sometimes the other. Interrupts can occur here.
static void work(uint32_t item)
{
    kernel_unlock();
    for (volatile uint32_t i = item * 7919 % 256; i > 0; i--) {
    }
    kernel_lock();
}

static void produce(void *argument)
{
    for (size_t item = (uintptr_t)argument; item < expected; item += PRODUCERS) {
        work((uint32_t)item);
        put((uint32_t)item);
    }
}

static void consume(void *argument)
{
    (void)argument;
    for (;;) {
        uint32_t item = get();
        arrived[item]++;
        total++;
        if (total == expected) {
            thread_wake(&all_done);
        }
        work(item / 3);
    }
}

static void never_stop(void *argument)
{
    (void)argument;
    kernel_unlock();
    for (;;) {
    }
}

static void test_producers(const char *what, unsigned priority, size_t items)
{
    expected = items;
    total = 0;
    for (size_t i = 0; i < items; i++) {
        arrived[i] = 0;
    }
    for (uintptr_t i = 0; i < CONSUMERS; i++) {
        create("consumer", priority, consume, i);
    }
    for (uintptr_t i = 0; i < PRODUCERS; i++) {
        create("producer", priority, produce, i);
    }
    while (total < expected) {
        thread_wait(&all_done);
    }

    size_t lost = 0;
    size_t repeated = 0;
    for (size_t i = 0; i < items; i++) {
        lost += arrived[i] == 0;
        repeated += arrived[i] > 1;
    }
    kprintf("%s: %zu items, %zu lost, %zu repeated\n", what, total, lost, repeated);
}

_Noreturn void kernel_main(const struct boot_info *info)
{
    arch_serial_init();
    arch_exceptions_init();
    pages_init(info);
    arch_paging_init(info);
    pages_add_boot_data(info);
    threads_init();
    arch_interrupts_init(info);

    test_sleep();
    test_priority();

    // The greedy thread uses its whole turn whenever all others wait. So the long
    // round has a higher priority, and the greedy thread gets only what is left.
    create("greedy", PRIORITY_NORMAL, never_stop, 0);
    test_producers("Same priority", PRIORITY_NORMAL, 1500);
    test_producers("High priority", PRIORITY_HIGH, MAX_ITEMS);
    kprintf("The system is halted\n");
    arch_halt();
}
