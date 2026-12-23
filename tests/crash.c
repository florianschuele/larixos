// Copyright 2026 Florian Schuele
// SPDX-License-Identifier: Apache-2.0
//
// A kernel that crashes on purpose. The build links it in place of
// kernel/main.c, once for each kind of crash.

#include <stddef.h>
#include <stdint.h>

#include "arch.h"
#include "boot.h"
#include "kprintf.h"
#include "pages.h"
#include "screen.h"
#include "thread.h"

#if defined(CRASH_divide)
__attribute__((noinline)) static void crash(void)
{
    static volatile int number = 100;
    static volatile int zero;
    kprintf("%d\n", number / zero);
}
#elif defined(CRASH_page_fault)
__attribute__((noinline)) static void crash(void)
{
    *(volatile uint32_t *)0xdead0000 = 1;
}
#elif defined(CRASH_twice)
// Damages the frame pointer, so that the stack trace crashes as well.
__attribute__((noinline)) static void crash(void)
{
    *(volatile uint64_t *)__builtin_frame_address(0) = 0xdead0000;
}
#elif defined(CRASH_broken_stack)
// The CPU cannot store anything on this stack, not even the first error.
__attribute__((noinline)) static void crash(void)
{
    __asm__ volatile("movq %0, %%rsp\n pushq $0" : : "r"(0xdead0000UL));
}
#elif defined(CRASH_stack_overflow)
__attribute__((noinline)) static void crash(void)
{
    static volatile int depth;
    depth++;
    if (depth > 0) {
        crash();
    }
    depth--; // Keeps the compiler from turning the call into a loop.
}
#elif defined(CRASH_thread_overflow)
__attribute__((noinline)) static void overflow(void *argument)
{
    static volatile int depth;
    depth++;
    if (depth > 0) {
        overflow(argument);
    }
    depth--;
}

static void crash(void)
{
    thread_create("deep", PRIORITY_HIGH, overflow, NULL);
    thread_yield();
}
#elif defined(CRASH_write_code)
__attribute__((noinline)) static void crash(void)
{
    *(volatile uint8_t *)(uintptr_t)kprintf = 0;
}
#elif defined(CRASH_run_data)
__attribute__((noinline)) static void crash(void)
{
    static uint8_t return_instruction[] = {0xc3};
    __asm__ volatile("call *%0" : : "r"(return_instruction));
}
#endif

_Noreturn void kernel_main(const struct boot_info *info)
{
    arch_serial_init();
    arch_exceptions_init();
    screen_init(&info->screen);
    pages_init(info);
    arch_paging_init(info);
    kprintf("Crashing on purpose\n");
    crash();
#if defined(CRASH_twice)
    __builtin_trap();
#endif
    kprintf("The crash did not happen\n");
    arch_halt();
}
