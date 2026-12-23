// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// A kernel that checks how threads take turns. The build links it in place of
// kernel/main.c.

#include <stddef.h>
#include <stdint.h>

#include "arch.h"
#include "boot.h"
#include "kprintf.h"
#include "pages.h"
#include "panic.h"
#include "thread.h"

// The order in which things happen, one letter each.
static char order[100];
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

static void create(const char *name, unsigned priority, thread_function *function)
{
    if (!thread_create(name, priority, function, (void *)name)) {
        panic("not enough memory for a thread");
    }
}

static void three_times(void *name)
{
    for (int i = 0; i < 3; i++) {
        record(*(const char *)name);
        thread_yield();
    }
}

static int ended;

static int changed; // Registers with a wrong value after switching threads.

// Fills the registers that a function must keep unchanged, lets other threads run
// and compares. rbp is not tested, because every function already saves it for the
// stack trace.
static void fill_registers(uint64_t value)
{
    __asm__ volatile(
        ".set offset, 0\n"
        ".irp name, rbx, r12, r13, r14, r15\n"
        "    movq %1, %%\\name\n"
        "    addq $offset, %%\\name\n"
        "    .set offset, offset + 1\n"
        ".endr\n"
        "call thread_yield\n"
        ".set offset, 0\n"
        ".irp name, rbx, r12, r13, r14, r15\n"
        "    movq %1, %%rax\n"
        "    addq $offset, %%rax\n"
        "    cmpq %%rax, %%\\name\n"
        "    je 1f\n"
        "    incl %0\n"
        "1:\n"
        "    .set offset, offset + 1\n"
        ".endr\n"
        : "+m"(changed)
        : "m"(value)
        : "rax", "rbx", "rcx", "rdx", "rsi", "rdi", "r8", "r9", "r10", "r11", "r12",
          "r13", "r14", "r15", "cc", "memory");
}

static void use_registers(void *name)
{
    for (int i = 0; i < 1000; i++) {
        fill_registers(*(const uint8_t *)name * 0x123456789UL);
    }
    ended++;
}

static void do_nothing(void *name)
{
    (void)name;
    ended++;
}

// Runs only when no thread with a higher priority is left.
static void finish(void *name)
{
    (void)name;
    record('l');
    print_order("Low priority last");
    kprintf("The system is halted\n");
    arch_halt();
}

_Noreturn void kernel_main(const struct boot_info *info)
{
    arch_serial_init();
    arch_exceptions_init();
    pages_init(info);
    arch_paging_init(info);
    pages_add_boot_data(info);

    create("a", PRIORITY_NORMAL, three_times);
    create("b", PRIORITY_NORMAL, three_times);
    create("c", PRIORITY_NORMAL, three_times);
    for (int i = 0; i < 4; i++) {
        record('-');
        thread_yield();
    }
    print_order("Taking turns");

    create("low", PRIORITY_LOW, finish);
    record('1');
    create("high", PRIORITY_HIGH, three_times);
    record('2');
    thread_yield();
    record('3');
    print_order("High priority first");

    create("x", PRIORITY_NORMAL, use_registers);
    create("y", PRIORITY_NORMAL, use_registers);
    create("z", PRIORITY_NORMAL, use_registers);
    while (ended < 3) {
        thread_yield();
    }
    kprintf("%d registers changed\n", changed);

    // Each thread ends before the next one starts.
    size_t before = pages_available();
    ended = 0;
    for (int i = 0; i < 100000; i++) {
        create("short", PRIORITY_HIGH, do_nothing);
        thread_yield();
    }
    kprintf("%d threads ended, %zu pages lost\n", ended, before - pages_available());

    // Many threads at the same time.
    ended = 0;
    for (int i = 0; i < 1000; i++) {
        create("many", PRIORITY_NORMAL, do_nothing);
    }
    thread_yield();
    kprintf("%d of 1000 threads ended\n", ended);

    record('m');
    thread_exit();
}
